//! Pitch-preserving time-stretch for video sound at speeds other than 1x (voidreel patch).
//!
//! WSOLA: Hann-windowed grains `GRAIN` long are overlap-added at a fixed output hop of half a
//! grain, while the read position advances by `hop * speed`. Each grain's start is moved by up
//! to `SEARCH` to where it best continues the previous grain's waveform, so voices keep their
//! pitch without the warble of plain overlap-add.

/// Grain length in seconds.
const GRAIN: f64 = 0.040;
/// How far each grain may move to line up with the previous one, in seconds.
const SEARCH: f64 = 0.012;
/// Correlation is measured on every `DECIMATE`th frame, and offsets tried in steps of
/// `DECIMATE / 2`, so the search stays cheap enough for the real-time sound thread.
const DECIMATE: usize = 4;

/// Speeds the stretcher plays sound at; outside them the clip stays silent, as before.
pub(crate) const AUDIBLE: std::ops::RangeInclusive<f64> = 0.2..=4.01;

pub(crate) fn audible(speed: f64) -> bool {
    speed.is_finite() && AUDIBLE.contains(&speed)
}

/// Reads `n` interleaved frames starting at media time `t`; frames with no sound are zero.
pub(crate) trait Source {
    fn read(&self, t: f64, n: usize, out: &mut Vec<f32>);
}

#[derive(Debug)]
pub(crate) struct Stretch {
    channels: usize,
    sample_rate: f64,
    speed: f64,
    grain: usize,
    hop: usize,
    search: usize,
    window: Vec<f32>,
    /// Media time where the next grain would start with no alignment.
    pos: f64,
    /// Media time that would continue the last grain's waveform seamlessly.
    natural: Option<f64>,
    /// The last grain's windowed second half, waiting to be added to the next one's first.
    tail: Vec<f32>,
    /// Finished frames not yet handed out, and how many of them were already read.
    ready: Vec<f32>,
    taken: usize,
    grain_buf: Vec<f32>,
    probe: Vec<f32>,
}

impl Stretch {
    pub(crate) fn new(channels: usize, sample_rate: f64, speed: f64, at: f64) -> Self {
        let hop = ((GRAIN * sample_rate / 2.0).round() as usize).max(16);
        let grain = hop * 2;
        let search = ((SEARCH * sample_rate).round() as usize).max(DECIMATE);
        // Periodic Hann: two copies offset by half a grain sum to exactly one.
        let window = (0..grain)
            .map(|i| {
                let x = i as f64 / grain as f64;
                (0.5 - 0.5 * (2.0 * std::f64::consts::PI * x).cos()) as f32
            })
            .collect();
        Self {
            channels,
            sample_rate,
            speed,
            grain,
            hop,
            search,
            window,
            pos: at,
            natural: None,
            tail: vec![0.0; hop * channels],
            ready: Vec::new(),
            taken: 0,
            grain_buf: Vec::new(),
            probe: Vec::new(),
        }
    }

    pub(crate) fn speed(&self) -> f64 {
        self.speed
    }

    /// Fills `out` (interleaved) with stretched sound read from `src`.
    pub(crate) fn render(&mut self, src: &impl Source, out: &mut [f32]) {
        let ch = self.channels;
        let mut written = 0;
        while written < out.len() {
            if self.taken >= self.ready.len() {
                self.next_grain(src);
            }
            let n = (self.ready.len() - self.taken).min(out.len() - written);
            out[written..written + n].copy_from_slice(&self.ready[self.taken..self.taken + n]);
            self.taken += n;
            written += n;
        }
        debug_assert_eq!(out.len() % ch.max(1), 0);
    }

    /// Mono sum of frame `i` of an interleaved buffer.
    fn mono(buf: &[f32], ch: usize, i: usize) -> f32 {
        buf[i * ch..(i + 1) * ch].iter().sum()
    }

    /// Where the grain nominally at `self.pos` should start to continue the last one best.
    fn align(&mut self, src: &impl Source) -> f64 {
        let Some(natural) = self.natural else {
            return self.pos;
        };
        let (ch, sr, hop, search) = (self.channels, self.sample_rate, self.hop, self.search);
        // The waveform that would follow the last grain, and the region the next may start in.
        let mut target = Vec::new();
        src.read(natural, hop, &mut target);
        let start = self.pos - search as f64 / sr;
        src.read(start, hop + 2 * search, &mut self.probe);
        let target_energy: f32 = (0..hop).step_by(DECIMATE).map(|i| Self::mono(&target, ch, i).powi(2)).sum();
        if target_energy <= 1e-9 {
            return self.pos;
        }
        let mut best = (f32::MIN, search);
        for offset in (0..=2 * search).step_by(DECIMATE / 2) {
            let (mut dot, mut energy) = (0.0f32, 0.0f32);
            for i in (0..hop).step_by(DECIMATE) {
                let c = Self::mono(&self.probe, ch, offset + i);
                dot += c * Self::mono(&target, ch, i);
                energy += c * c;
            }
            let score = dot / (energy.sqrt() + 1e-6);
            if score > best.0 {
                best = (score, offset);
            }
        }
        start + best.1 as f64 / sr
    }

    fn next_grain(&mut self, src: &impl Source) {
        let ch = self.channels;
        let at = self.align(src);
        src.read(at, self.grain, &mut self.grain_buf);
        for (i, w) in self.window.iter().enumerate() {
            for s in &mut self.grain_buf[i * ch..(i + 1) * ch] {
                *s *= w;
            }
        }
        let half = self.hop * ch;
        self.ready.clear();
        self.ready.extend(self.tail.iter().zip(&self.grain_buf[..half]).map(|(a, b)| a + b));
        self.tail.copy_from_slice(&self.grain_buf[half..2 * half]);
        self.taken = 0;
        self.natural = Some(at + self.hop as f64 / self.sample_rate);
        self.pos += self.hop as f64 * self.speed / self.sample_rate;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 220 Hz sine, stereo, from media time 0 on.
    struct Sine(f64);

    impl Source for Sine {
        fn read(&self, t: f64, n: usize, out: &mut Vec<f32>) {
            out.clear();
            for i in 0..n {
                let time = t + i as f64 / self.0;
                let v = if time < 0.0 { 0.0 } else { (time * 220.0 * std::f64::consts::TAU).sin() as f32 * 0.5 };
                out.extend([v, v]);
            }
        }
    }

    /// Zero crossings per second of the left channel, skipping the fade-in.
    fn pitch(buf: &[f32], sr: f64) -> f64 {
        let left: Vec<f32> = buf.chunks(2).map(|f| f[0]).skip(4_800).collect();
        let crossings = left.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
        crossings as f64 / 2.0 / (left.len() as f64 / sr)
    }

    #[test]
    fn keeps_pitch_and_level_at_other_speeds() {
        let sr = 48_000.0;
        for speed in [0.5, 1.5, 2.0, 3.0] {
            let mut s = Stretch::new(2, sr, speed, 0.0);
            let mut out = vec![0.0; 48_000 * 2];
            s.render(&Sine(sr), &mut out);
            let hz = pitch(&out, sr);
            assert!((hz - 220.0).abs() < 6.0, "speed {speed}: {hz} Hz");
            let peak = out[9_600..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((0.4..0.6).contains(&peak), "speed {speed}: peak {peak}");
            // A second of output covers `speed` seconds of media.
            assert!((s.pos - speed).abs() < 0.05, "speed {speed}: read to {}", s.pos);
        }
    }

    #[test]
    fn audible_range() {
        assert!(audible(2.0) && audible(0.25) && audible(4.0));
        assert!(!audible(8.0) && !audible(f64::NAN));
    }

    #[test]
    fn the_feed_plays_sound_at_double_speed() {
        use super::super::playout::{Feed, Playout};
        let (sr, ch) = (48_000.0, 2usize);
        let mut feed = Feed::new();
        // Four seconds of a 220 Hz sine in 100 ms chunks, as the decoder pushes them.
        for k in 0..40 {
            let pts = k as f64 * 0.1;
            let mut v = Vec::new();
            Sine(sr).read(pts, 4_800, &mut v);
            feed.push_pcm(pts, v, ch, sr, 0.0);
        }
        let mut playout = Playout::new(ch, sr);
        let mut heard = Vec::new();
        let block = 480; // 10 ms device writes
        for i in 0..100 {
            let want = i as f64 * block as f64 / sr * 2.0;
            let mut out = vec![0.0; block * ch];
            let off = feed.fill_at(&mut playout, &mut out, ch, sr, 2.0, want, want);
            assert!(off.is_none(), "pictures keep the clock at 2x");
            heard.extend(out);
        }
        let hz = pitch(&heard, sr);
        assert!((hz - 220.0).abs() < 6.0, "{hz} Hz");
        let peak = heard[9_600..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.4, "sound at 2x, peak {peak}");
    }
}
