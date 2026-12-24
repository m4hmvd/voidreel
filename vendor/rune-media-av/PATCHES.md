# Local patches to rune-media-av

Copied from https://github.com/anomalyco/rune at rev `a7d992412fea7099612f56abfa0741921b1bfd36`
(`crates/rune-media-av`, MIT License; see `LICENSE-rune`). voidreel uses it through
`[patch."https://github.com/anomalyco/rune"]` in the top-level `Cargo.toml`. Its sibling Rune
crates still come from git at the same rev, so there is one copy of each.

## Sound at speeds other than 1x on Windows

Upstream, the Windows video player fades sound out whenever the speed isn't exactly 1x
(`video/windows/audio.rs` only took the clock when `rate == 1`). This patch:

- adds `src/video/stretch.rs`, a pitch-preserving WSOLA time-stretcher (40 ms Hann grains,
  ±12 ms alignment search), with tests;
- adds `Feed::fill_at` in `src/video/playout.rs`, which plays sound at the clock's speed through
  the stretcher and reports no drift, so pictures keep the clock at other speeds; at 1x it is
  the original `Feed::fill`;
- lets `src/video/windows/audio.rs` keep its stream running at speeds in `0.2..=4.0` and call
  `fill_at`.

## Surround sound on Windows

Upstream, a video with 5.1 or 7.1 sound plays silent on Windows: `video/windows/mf.rs` asks
Media Foundation for float audio with the track's own channel count, and
`video/windows/audio/stream.rs` then opens the WASAPI stream with a plain `WAVEFORMATEX`, which
Windows only accepts for one or two channels, so the stream never opens. This patch makes `sound`
in `video/windows/mf.rs` ask the decoder for stereo when the track has more than two channels,
and fall back to the track's own layout when the decoder can't mix it down.

## Audio tracks and sound delay

Upstream plays a clip's first audio track, always in step with the picture. This patch adds:

- `audio_tracks(source)` and `AudioTrack` in `src/video/probe.rs` (Windows: each audio stream's
  `MF_SD_LANGUAGE`, `MF_SD_STREAM_NAME` and channel count, read in `video/windows/probe.rs`);
- `Player::set_audio_track` / `audio_track`, carried in `Control` and the Windows `Job` to
  `mf::open`, which opens that audio stream (`mf::audio_streams`) instead of the first. It
  applies when the clip opens: voidreel switches by opening the clip again at the same time;
- `Player::set_audio_delay` / `audio_delay` and `MAX_AUDIO_DELAY` (2 s), carried through the
  Windows `Inbox` to `Feed::delay` in `src/video/playout.rs`. `Feed::fill_at` takes the sound
  from `delay` seconds before the clock, so changing it is a jump that re-syncs with a de-click
  ramp and never nudges the clock. Tested by `audio_delay_plays_sound_from_earlier_or_later` in
  `playout_tests.rs`.

Manifest changes: workspace inheritance replaced with explicit values, sibling crates pointed at
git, and integration tests (which need the whole Rune repository's fixtures) removed.
Some unit tests also read fixtures from the Rune repository and fail here for that reason alone.

Run this crate's tests on their own with `cargo test --manifest-path vendor/rune-media-av/Cargo.toml --lib --release -- stretch`.

To drop the patch, delete this folder and the `[patch]` section.
