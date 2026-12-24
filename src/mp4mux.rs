//! Joins MP4 files without re-encoding: reads the tracks of each input (plain or fragmented MP4,
//! as YouTube's separate video and audio downloads are) and writes them together into one plain
//! MP4 with its index first, so it opens and seeks quickly. The samples are copied as they are.

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// One coded frame or audio packet, where it is in its source file and when it plays.
#[derive(Clone, Debug)]
struct Sample {
    offset: u64,
    size: u32,
    duration: u32,
    /// Composition time offset (B-frames), in the track's timescale.
    cts: i32,
    sync: bool,
}

/// A track read from an input file.
#[derive(Debug)]
pub(crate) struct Track {
    source: usize,
    id: u32,
    handler: [u8; 4],
    timescale: u32,
    language: u16,
    width: u32,
    height: u32,
    hdlr: Vec<u8>,
    media_header: Vec<u8>,
    stsd: Vec<u8>,
    samples: Vec<Sample>,
}

impl Track {
    pub(crate) fn is_video(&self) -> bool {
        &self.handler == b"vide"
    }

    pub(crate) fn is_audio(&self) -> bool {
        &self.handler == b"soun"
    }

    fn duration(&self) -> u64 {
        self.samples.iter().map(|s| u64::from(s.duration)).sum()
    }
}

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_owned())
}

fn u16_at(d: &[u8], at: usize) -> io::Result<u16> {
    d.get(at..at + 2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .ok_or_else(|| bad("box too short"))
}

fn u32_at(d: &[u8], at: usize) -> io::Result<u32> {
    d.get(at..at + 4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| bad("box too short"))
}

fn u64_at(d: &[u8], at: usize) -> io::Result<u64> {
    d.get(at..at + 8)
        .map(|b| u64::from_be_bytes(b.try_into().unwrap_or_default()))
        .ok_or_else(|| bad("box too short"))
}

/// A box inside a buffer: its type, its contents, and the whole box with its header.
struct Bx<'a> {
    kind: [u8; 4],
    body: &'a [u8],
    whole: &'a [u8],
}

/// The boxes directly inside `data`.
fn children(data: &[u8]) -> io::Result<Vec<Bx<'_>>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 8 <= data.len() {
        let mut size = u64::from(u32_at(data, at)?);
        let kind: [u8; 4] = data[at + 4..at + 8].try_into().unwrap_or_default();
        let mut head = 8u64;
        if size == 1 {
            size = u64_at(data, at + 8)?;
            head = 16;
        } else if size == 0 {
            size = (data.len() - at) as u64;
        }
        let end = at as u64 + size;
        if size < head || end > data.len() as u64 {
            return Err(bad("a box runs past its parent"));
        }
        let end = end as usize;
        out.push(Bx {
            kind,
            body: &data[at + head as usize..end],
            whole: &data[at..end],
        });
        at = end;
    }
    Ok(out)
}

fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> io::Result<Option<Bx<'a>>> {
    Ok(children(data)?.into_iter().find(|b| &b.kind == kind))
}

fn need<'a>(data: &'a [u8], kind: &[u8; 4]) -> io::Result<Bx<'a>> {
    child(data, kind)?.ok_or_else(|| bad(&format!("no {} box", String::from_utf8_lossy(kind))))
}

/// Defaults a fragmented file gives each track in `moov/mvex/trex`.
#[derive(Clone, Copy, Default)]
struct Defaults {
    duration: u32,
    size: u32,
    flags: u32,
}

/// Reads every track of an MP4 file. Only the index boxes are read into memory.
pub(crate) fn read_tracks(path: &Path, source: usize) -> io::Result<Vec<Track>> {
    const MAX_BOX: u64 = 256 << 20;
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut moov: Option<Vec<u8>> = None;
    let mut moofs: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut pos = 0u64;
    while pos + 8 <= len {
        f.seek(SeekFrom::Start(pos))?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8])?;
        let mut size = u64::from(u32::from_be_bytes([h[0], h[1], h[2], h[3]]));
        let kind: [u8; 4] = [h[4], h[5], h[6], h[7]];
        let mut head = 8;
        if size == 1 {
            f.read_exact(&mut h[8..16])?;
            size = u64::from_be_bytes(h[8..16].try_into().unwrap_or_default());
            head = 16;
        } else if size == 0 {
            size = len - pos;
        }
        if size < head || pos + size > len {
            return Err(bad("the file ends inside a box"));
        }
        if &kind == b"moov" || &kind == b"moof" {
            if size > MAX_BOX {
                return Err(bad("an index box is too large"));
            }
            let mut buf = vec![0u8; size as usize];
            f.seek(SeekFrom::Start(pos))?;
            f.read_exact(&mut buf)?;
            let body = buf[head as usize..].to_vec();
            if &kind == b"moov" {
                moov = Some(body);
            } else {
                moofs.push((pos, body));
            }
        }
        pos += size;
    }
    let moov = moov.ok_or_else(|| bad("no moov box: not an MP4 file"))?;
    let mut defaults = std::collections::HashMap::new();
    if let Some(mvex) = child(&moov, b"mvex")? {
        for trex in children(mvex.body)?
            .into_iter()
            .filter(|b| &b.kind == b"trex")
        {
            let d = trex.body;
            defaults.insert(
                u32_at(d, 4)?,
                Defaults {
                    duration: u32_at(d, 12)?,
                    size: u32_at(d, 16)?,
                    flags: u32_at(d, 20)?,
                },
            );
        }
    }
    let mut tracks = Vec::new();
    for trak in children(&moov)?.into_iter().filter(|b| &b.kind == b"trak") {
        let mut track = read_trak(trak.body, source)?;
        let d = defaults.get(&track.id).copied().unwrap_or_default();
        for (moof_at, moof) in &moofs {
            read_fragment(&mut track, *moof_at, moof, d)?;
        }
        if !track.samples.is_empty() && (track.is_video() || track.is_audio()) {
            tracks.push(track);
        }
    }
    Ok(tracks)
}

/// A track's description and, for a plain MP4, its samples from the sample table.
fn read_trak(trak: &[u8], source: usize) -> io::Result<Track> {
    let tkhd = need(trak, b"tkhd")?.body;
    let v1 = tkhd.first() == Some(&1);
    let id = u32_at(tkhd, if v1 { 20 } else { 12 })?;
    let base = if v1 { 36 } else { 24 };
    let (width, height) = (u32_at(tkhd, base + 52)?, u32_at(tkhd, base + 56)?);
    let mdia = need(trak, b"mdia")?.body;
    let mdhd = need(mdia, b"mdhd")?.body;
    let m1 = mdhd.first() == Some(&1);
    let timescale = u32_at(mdhd, if m1 { 20 } else { 12 })?;
    let language = u16_at(mdhd, if m1 { 32 } else { 20 })?;
    let hdlr = need(mdia, b"hdlr")?;
    let handler: [u8; 4] = hdlr
        .body
        .get(8..12)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| bad("short hdlr"))?;
    let minf = need(mdia, b"minf")?.body;
    let media_header = child(minf, b"vmhd")?
        .or(child(minf, b"smhd")?)
        .map(|b| b.whole.to_vec())
        .unwrap_or_else(|| {
            if &handler == b"vide" {
                full_box(b"vmhd", 0, 1, &[0; 8])
            } else {
                full_box(b"smhd", 0, 0, &[0; 4])
            }
        });
    let stbl = need(minf, b"stbl")?.body;
    let stsd = need(stbl, b"stsd")?.whole.to_vec();
    let samples = table_samples(stbl)?;
    if timescale == 0 {
        return Err(bad("a track has no timescale"));
    }
    Ok(Track {
        source,
        id,
        handler,
        timescale,
        language,
        width,
        height,
        hdlr: hdlr.whole.to_vec(),
        media_header,
        stsd,
        samples,
    })
}

/// The samples a plain MP4 lists in `stbl` (none for a fragmented one).
fn table_samples(stbl: &[u8]) -> io::Result<Vec<Sample>> {
    let stsz = need(stbl, b"stsz")?.body;
    let fixed = u32_at(stsz, 4)?;
    let count = u32_at(stsz, 8)? as usize;
    if count == 0 {
        return Ok(Vec::new());
    }
    let size_of = |i: usize| {
        if fixed != 0 {
            Ok(fixed)
        } else {
            u32_at(stsz, 12 + 4 * i)
        }
    };
    let mut durations = Vec::with_capacity(count);
    let stts = need(stbl, b"stts")?.body;
    for e in 0..u32_at(stts, 4)? as usize {
        let (n, delta) = (u32_at(stts, 8 + 8 * e)?, u32_at(stts, 12 + 8 * e)?);
        durations.extend(std::iter::repeat_n(delta, n as usize));
    }
    let mut cts = Vec::new();
    if let Some(ctts) = child(stbl, b"ctts")? {
        for e in 0..u32_at(ctts.body, 4)? as usize {
            let (n, off) = (
                u32_at(ctts.body, 8 + 8 * e)?,
                u32_at(ctts.body, 12 + 8 * e)? as i32,
            );
            cts.extend(std::iter::repeat_n(off, n as usize));
        }
    }
    let syncs: Option<std::collections::HashSet<u32>> = match child(stbl, b"stss")? {
        Some(stss) => Some(
            (0..u32_at(stss.body, 4)? as usize)
                .map(|e| u32_at(stss.body, 8 + 4 * e))
                .collect::<io::Result<_>>()?,
        ),
        None => None,
    };
    let chunks: Vec<u64> = if let Some(stco) = child(stbl, b"stco")? {
        (0..u32_at(stco.body, 4)? as usize)
            .map(|e| u32_at(stco.body, 8 + 4 * e).map(u64::from))
            .collect::<io::Result<_>>()?
    } else {
        let co64 = need(stbl, b"co64")?.body;
        (0..u32_at(co64, 4)? as usize)
            .map(|e| u64_at(co64, 8 + 8 * e))
            .collect::<io::Result<_>>()?
    };
    let stsc = need(stbl, b"stsc")?.body;
    let runs: Vec<(u32, u32)> = (0..u32_at(stsc, 4)? as usize)
        .map(|e| Ok((u32_at(stsc, 8 + 12 * e)?, u32_at(stsc, 12 + 12 * e)?)))
        .collect::<io::Result<_>>()?;
    let mut samples = Vec::with_capacity(count);
    for (c, &chunk_at) in chunks.iter().enumerate() {
        let number = c as u32 + 1;
        let per = runs
            .iter()
            .rev()
            .find(|(first, _)| *first <= number)
            .map_or(0, |r| r.1);
        let mut at = chunk_at;
        for _ in 0..per {
            let i = samples.len();
            if i >= count {
                break;
            }
            let size = size_of(i)?;
            samples.push(Sample {
                offset: at,
                size,
                duration: durations.get(i).copied().unwrap_or(0),
                cts: cts.get(i).copied().unwrap_or(0),
                sync: syncs.as_ref().is_none_or(|s| s.contains(&(i as u32 + 1))),
            });
            at += u64::from(size);
        }
    }
    Ok(samples)
}

/// Adds the samples one `moof` holds for `track`.
fn read_fragment(track: &mut Track, moof_at: u64, moof: &[u8], d: Defaults) -> io::Result<()> {
    let video = track.is_video();
    for traf in children(moof)?.into_iter().filter(|b| &b.kind == b"traf") {
        let tfhd = need(traf.body, b"tfhd")?.body;
        if u32_at(tfhd, 4)? != track.id {
            continue;
        }
        let flags = u32_at(tfhd, 0)? & 0xff_ffff;
        let mut at = 8;
        let mut base = moof_at;
        if flags & 0x1 != 0 {
            base = u64_at(tfhd, at)?;
            at += 8;
        }
        if flags & 0x2 != 0 {
            at += 4;
        }
        let mut dd = d;
        if flags & 0x8 != 0 {
            dd.duration = u32_at(tfhd, at)?;
            at += 4;
        }
        if flags & 0x10 != 0 {
            dd.size = u32_at(tfhd, at)?;
            at += 4;
        }
        if flags & 0x20 != 0 {
            dd.flags = u32_at(tfhd, at)?;
        }
        let mut cursor = base;
        for trun in children(traf.body)?
            .into_iter()
            .filter(|b| &b.kind == b"trun")
        {
            let t = trun.body;
            let tf = u32_at(t, 0)? & 0xff_ffff;
            let count = u32_at(t, 4)? as usize;
            let mut at = 8;
            if tf & 0x1 != 0 {
                cursor = base.wrapping_add_signed(i64::from(u32_at(t, at)? as i32));
                at += 4;
            }
            let mut first_flags = None;
            if tf & 0x4 != 0 {
                first_flags = Some(u32_at(t, at)?);
                at += 4;
            }
            for i in 0..count {
                let mut field = |on: bool| -> io::Result<Option<u32>> {
                    if on {
                        let v = u32_at(t, at)?;
                        at += 4;
                        Ok(Some(v))
                    } else {
                        Ok(None)
                    }
                };
                let duration = field(tf & 0x100 != 0)?.unwrap_or(dd.duration);
                let size = field(tf & 0x200 != 0)?.unwrap_or(dd.size);
                let sflags = field(tf & 0x400 != 0)?
                    .or(if i == 0 { first_flags } else { None })
                    .unwrap_or(dd.flags);
                let cts = field(tf & 0x800 != 0)?.unwrap_or(0) as i32;
                track.samples.push(Sample {
                    offset: cursor,
                    size,
                    duration,
                    cts,
                    sync: !video || sflags & 0x1_0000 == 0,
                });
                cursor += u64::from(size);
            }
        }
    }
    Ok(())
}

fn bx(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&(body.len() as u32 + 8).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

fn full_box(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(body.len() + 4);
    b.extend_from_slice(&((u32::from(version) << 24) | flags).to_be_bytes());
    b.extend_from_slice(body);
    bx(kind, &b)
}

const MATRIX: [u32; 9] = [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000];
const MOVIE_TIMESCALE: u64 = 1000;

/// Writes `tracks` into one plain MP4 at `out`, reading their samples from `sources`.
pub(crate) fn write(tracks: &[Track], sources: &[&Path], out: &Path) -> io::Result<()> {
    // Chunks of about half a second, interleaved by time, so playback reads mostly forward.
    let mut chunks: Vec<(f64, usize, std::ops::Range<usize>)> = Vec::new();
    for (t, track) in tracks.iter().enumerate() {
        let (mut start, mut time, mut bytes) = (0usize, 0u64, 0u64);
        let mut chunk_time = 0u64;
        for (i, s) in track.samples.iter().enumerate() {
            if i > start
                && (time - chunk_time >= u64::from(track.timescale) / 2 || bytes >= 1 << 20)
            {
                chunks.push((chunk_time as f64 / f64::from(track.timescale), t, start..i));
                start = i;
                chunk_time = time;
                bytes = 0;
            }
            time += u64::from(s.duration);
            bytes += u64::from(s.size);
        }
        chunks.push((
            chunk_time as f64 / f64::from(track.timescale),
            t,
            start..track.samples.len(),
        ));
    }
    chunks.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let data_len: u64 = tracks
        .iter()
        .flat_map(|t| &t.samples)
        .map(|s| u64::from(s.size))
        .sum();
    let wide = data_len > u64::from(u32::MAX) - (64 << 20);
    let ftyp = bx(b"ftyp", b"isom\0\0\x02\0isomiso2avc1mp41");
    let mdat_head = if wide { 16 } else { 8 };
    // The index's size doesn't depend on the offsets in it: measure it, then write it for real.
    let mut offsets = vec![Vec::new(); tracks.len()];
    for (_, t, range) in &chunks {
        offsets[*t].push((range.clone(), 0u64));
    }
    let first = moov(tracks, &offsets, wide);
    let mut at = (ftyp.len() + first.len() + mdat_head) as u64;
    let mut seen = vec![0usize; tracks.len()];
    for (_, t, range) in &chunks {
        offsets[*t][seen[*t]].1 = at;
        seen[*t] += 1;
        at += tracks[*t].samples[range.clone()]
            .iter()
            .map(|s| u64::from(s.size))
            .sum::<u64>();
    }
    let moov = moov(tracks, &offsets, wide);
    debug_assert_eq!(moov.len(), first.len());

    let part = out.with_extension("joining");
    let result = (|| -> io::Result<()> {
        let mut w = BufWriter::with_capacity(1 << 20, File::create(&part)?);
        w.write_all(&ftyp)?;
        w.write_all(&moov)?;
        if wide {
            w.write_all(&1u32.to_be_bytes())?;
            w.write_all(b"mdat")?;
            w.write_all(&(data_len + 16).to_be_bytes())?;
        } else {
            w.write_all(&(data_len as u32 + 8).to_be_bytes())?;
            w.write_all(b"mdat")?;
        }
        let mut files: Vec<File> = sources.iter().map(File::open).collect::<io::Result<_>>()?;
        let mut buf = Vec::new();
        for (_, t, range) in &chunks {
            let track = &tracks[*t];
            let file = &mut files[track.source];
            // Copy runs of samples that sit next to each other in the source in one read.
            let samples = &track.samples[range.clone()];
            let mut i = 0;
            while i < samples.len() {
                let start = samples[i].offset;
                let mut end = start + u64::from(samples[i].size);
                let mut j = i + 1;
                while j < samples.len() && samples[j].offset == end {
                    end += u64::from(samples[j].size);
                    j += 1;
                }
                buf.resize((end - start) as usize, 0);
                file.seek(SeekFrom::Start(start))?;
                file.read_exact(&mut buf)?;
                w.write_all(&buf)?;
                i = j;
            }
        }
        w.flush()?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    let _ = std::fs::remove_file(out);
    std::fs::rename(&part, out)
}

/// The `moov` box: movie header and one `trak` per track, with chunk offsets.
fn moov(tracks: &[Track], chunks: &[Vec<(std::ops::Range<usize>, u64)>], wide: bool) -> Vec<u8> {
    let movie = |t: &Track| t.duration() * MOVIE_TIMESCALE / u64::from(t.timescale);
    let movie_len = tracks.iter().map(movie).max().unwrap_or(0);
    let mut mvhd = Vec::new();
    mvhd.extend_from_slice(&[0; 8]);
    mvhd.extend_from_slice(&(MOVIE_TIMESCALE as u32).to_be_bytes());
    mvhd.extend_from_slice(&(movie_len.min(u64::from(u32::MAX)) as u32).to_be_bytes());
    mvhd.extend_from_slice(&0x1_0000u32.to_be_bytes());
    mvhd.extend_from_slice(&0x0100u16.to_be_bytes());
    mvhd.extend_from_slice(&[0; 10]);
    MATRIX
        .iter()
        .for_each(|m| mvhd.extend_from_slice(&m.to_be_bytes()));
    mvhd.extend_from_slice(&[0; 24]);
    mvhd.extend_from_slice(&(tracks.len() as u32 + 1).to_be_bytes());
    let mut body = full_box(b"mvhd", 0, 0, &mvhd);
    for (i, t) in tracks.iter().enumerate() {
        body.extend(trak(t, i as u32 + 1, movie(t), &chunks[i], wide));
    }
    bx(b"moov", &body)
}

fn trak(
    t: &Track,
    id: u32,
    movie_len: u64,
    chunks: &[(std::ops::Range<usize>, u64)],
    wide: bool,
) -> Vec<u8> {
    let mut tkhd = Vec::new();
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&id.to_be_bytes());
    tkhd.extend_from_slice(&[0; 4]);
    tkhd.extend_from_slice(&(movie_len.min(u64::from(u32::MAX)) as u32).to_be_bytes());
    tkhd.extend_from_slice(&[0; 8]);
    tkhd.extend_from_slice(&[0; 4]); // layer, alternate group
    tkhd.extend_from_slice(&(if t.is_audio() { 0x0100u16 } else { 0 }).to_be_bytes());
    tkhd.extend_from_slice(&[0; 2]);
    MATRIX
        .iter()
        .for_each(|m| tkhd.extend_from_slice(&m.to_be_bytes()));
    tkhd.extend_from_slice(&t.width.to_be_bytes());
    tkhd.extend_from_slice(&t.height.to_be_bytes());
    let mut out = full_box(b"tkhd", 0, 3, &tkhd);

    // An edit list hides the B-frame delay, so the picture starts at zero.
    let first_cts = t.samples.first().map_or(0, |s| s.cts);
    if first_cts > 0 {
        let mut elst = Vec::new();
        elst.extend_from_slice(&1u32.to_be_bytes());
        elst.extend_from_slice(&(movie_len.min(u64::from(u32::MAX)) as u32).to_be_bytes());
        elst.extend_from_slice(&first_cts.to_be_bytes());
        elst.extend_from_slice(&0x1_0000u32.to_be_bytes());
        out.extend(bx(b"edts", &full_box(b"elst", 0, 0, &elst)));
    }

    let duration = t.duration();
    let mut mdhd = Vec::new();
    let v1 = duration > u64::from(u32::MAX);
    if v1 {
        mdhd.extend_from_slice(&[0; 16]);
        mdhd.extend_from_slice(&t.timescale.to_be_bytes());
        mdhd.extend_from_slice(&duration.to_be_bytes());
    } else {
        mdhd.extend_from_slice(&[0; 8]);
        mdhd.extend_from_slice(&t.timescale.to_be_bytes());
        mdhd.extend_from_slice(&(duration as u32).to_be_bytes());
    }
    mdhd.extend_from_slice(&t.language.to_be_bytes());
    mdhd.extend_from_slice(&[0; 2]);
    let mut mdia = full_box(b"mdhd", u8::from(v1), 0, &mdhd);
    mdia.extend_from_slice(&t.hdlr);

    let mut minf = t.media_header.clone();
    let mut dref = 1u32.to_be_bytes().to_vec();
    dref.extend(full_box(b"url ", 0, 1, &[]));
    minf.extend(bx(b"dinf", &full_box(b"dref", 0, 0, &dref)));
    minf.extend(bx(b"stbl", &stbl(t, chunks, wide)));
    mdia.extend(bx(b"minf", &minf));
    out.extend(bx(b"mdia", &mdia));
    bx(b"trak", &out)
}

/// Run-length pairs of equal values.
fn runs<T: PartialEq + Copy>(values: impl Iterator<Item = T>) -> Vec<(u32, T)> {
    let mut out: Vec<(u32, T)> = Vec::new();
    for v in values {
        match out.last_mut() {
            Some((n, last)) if *last == v => *n += 1,
            _ => out.push((1, v)),
        }
    }
    out
}

fn stbl(t: &Track, chunks: &[(std::ops::Range<usize>, u64)], wide: bool) -> Vec<u8> {
    let mut out = t.stsd.clone();
    let stts = runs(t.samples.iter().map(|s| s.duration));
    let mut b = (stts.len() as u32).to_be_bytes().to_vec();
    stts.iter().for_each(|(n, d)| {
        b.extend_from_slice(&n.to_be_bytes());
        b.extend_from_slice(&d.to_be_bytes());
    });
    out.extend(full_box(b"stts", 0, 0, &b));
    if t.samples.iter().any(|s| s.cts != 0) {
        let ctts = runs(t.samples.iter().map(|s| s.cts));
        let mut b = (ctts.len() as u32).to_be_bytes().to_vec();
        ctts.iter().for_each(|(n, c)| {
            b.extend_from_slice(&n.to_be_bytes());
            b.extend_from_slice(&c.to_be_bytes());
        });
        let version = u8::from(t.samples.iter().any(|s| s.cts < 0));
        out.extend(full_box(b"ctts", version, 0, &b));
    }
    let stsc = runs(chunks.iter().map(|(r, _)| r.len() as u32));
    let mut b = (stsc.len() as u32).to_be_bytes().to_vec();
    let mut first = 1u32;
    for (n, per) in &stsc {
        b.extend_from_slice(&first.to_be_bytes());
        b.extend_from_slice(&per.to_be_bytes());
        b.extend_from_slice(&1u32.to_be_bytes());
        first += n;
    }
    out.extend(full_box(b"stsc", 0, 0, &b));
    let mut b = 0u32.to_be_bytes().to_vec();
    b.extend_from_slice(&(t.samples.len() as u32).to_be_bytes());
    t.samples
        .iter()
        .for_each(|s| b.extend_from_slice(&s.size.to_be_bytes()));
    out.extend(full_box(b"stsz", 0, 0, &b));
    let mut b = (chunks.len() as u32).to_be_bytes().to_vec();
    if wide {
        chunks
            .iter()
            .for_each(|(_, at)| b.extend_from_slice(&at.to_be_bytes()));
        out.extend(full_box(b"co64", 0, 0, &b));
    } else {
        chunks
            .iter()
            .for_each(|(_, at)| b.extend_from_slice(&(*at as u32).to_be_bytes()));
        out.extend(full_box(b"stco", 0, 0, &b));
    }
    if t.samples.iter().any(|s| !s.sync) {
        let sync: Vec<u32> = (1..)
            .zip(&t.samples)
            .filter(|(_, s)| s.sync)
            .map(|(i, _)| i)
            .collect();
        let mut b = (sync.len() as u32).to_be_bytes().to_vec();
        sync.iter()
            .for_each(|i| b.extend_from_slice(&i.to_be_bytes()));
        out.extend(full_box(b"stss", 0, 0, &b));
    }
    out
}

/// Joins the video track of one file with the audio track of another into `out`. Either input
/// may be the video one.
pub(crate) fn join(a: &Path, b: &Path, out: &Path) -> io::Result<()> {
    let mut tracks = read_tracks(a, 0)?;
    tracks.extend(read_tracks(b, 1)?);
    let video = tracks
        .iter()
        .position(Track::is_video)
        .ok_or_else(|| bad("no video track"))?;
    let audio = tracks
        .iter()
        .position(Track::is_audio)
        .ok_or_else(|| bad("no audio track"))?;
    let mut keep = Vec::new();
    for (i, t) in tracks.into_iter().enumerate() {
        if i == video || i == audio {
            keep.push(t);
        }
    }
    keep.sort_by_key(|t| !t.is_video());
    write(&keep, &[a, b], out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ISO 639-2 code packed the way `mdhd` stores it.
    fn packed(code: &str) -> u16 {
        code.bytes().fold(0, |v, c| (v << 5) | u16::from(c - 0x60))
    }

    /// Makes a test file with two audio tracks: `VOIDREEL_MUX_A`'s picture and sound (English)
    /// plus `VOIDREEL_MUX_B`'s sound (Japanese), into `VOIDREEL_MUX_OUT`.
    #[test]
    #[ignore = "makes a test video from VOIDREEL_MUX_A and VOIDREEL_MUX_B"]
    fn make_two_audio_track_file() {
        let var = |k| std::path::PathBuf::from(std::env::var(k).expect(k));
        let (a, b, out) = (
            var("VOIDREEL_MUX_A"),
            var("VOIDREEL_MUX_B"),
            var("VOIDREEL_MUX_OUT"),
        );
        let mut tracks = read_tracks(&a, 0).unwrap();
        let mut second = read_tracks(&b, 1).unwrap();
        tracks.retain(|t| t.is_video() || t.is_audio());
        for t in tracks.iter_mut().filter(|t| t.is_audio()) {
            t.language = packed("eng");
        }
        let mut extra = second.remove(second.iter().position(Track::is_audio).unwrap());
        extra.language = packed("jpn");
        // Cut it to the picture's length, as a real dub would be.
        let video = tracks.iter().find(|t| t.is_video()).unwrap();
        let seconds = video.duration() as f64 / f64::from(video.timescale);
        let mut total = 0u64;
        let limit = (seconds * f64::from(extra.timescale)) as u64;
        extra.samples.retain(|s| {
            total += u64::from(s.duration);
            total <= limit
        });
        tracks.push(extra);
        tracks.sort_by_key(|t| !t.is_video());
        write(&tracks, &[&a, &b], &out).unwrap();
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("voidreel-mux-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    /// A one-track fragmented audio file like YouTube's: moov with trex defaults, then
    /// moof + mdat holding three samples of 5, 6 and 7 bytes (0..18).
    fn fragmented_audio(path: &Path) -> Vec<u8> {
        let mut trak_body = full_box(b"tkhd", 0, 3, &{
            let mut v = vec![0; 8];
            v.extend_from_slice(&1u32.to_be_bytes());
            v.extend_from_slice(&[0; 72]);
            v
        });
        let mut mdhd = vec![0; 8];
        mdhd.extend_from_slice(&1000u32.to_be_bytes());
        mdhd.extend_from_slice(&[0; 8]);
        let mut hdlr = vec![0; 4]; // pre_defined
        hdlr.extend_from_slice(b"soun");
        hdlr.extend_from_slice(&[0; 13]); // reserved, empty name
        let mut stsz = vec![0; 8];
        stsz.truncate(8);
        let stbl = [
            full_box(b"stsd", 0, 0, &0u32.to_be_bytes()),
            full_box(b"stts", 0, 0, &0u32.to_be_bytes()),
            full_box(b"stsc", 0, 0, &0u32.to_be_bytes()),
            full_box(b"stsz", 0, 0, &stsz),
            full_box(b"stco", 0, 0, &0u32.to_be_bytes()),
        ]
        .concat();
        let minf = [full_box(b"smhd", 0, 0, &[0; 4]), bx(b"stbl", &stbl)].concat();
        let mdia = [
            full_box(b"mdhd", 0, 0, &mdhd),
            full_box(b"hdlr", 0, 0, &hdlr),
            bx(b"minf", &minf),
        ]
        .concat();
        trak_body.extend(bx(b"mdia", &mdia));
        let mut trex = 1u32.to_be_bytes().to_vec();
        trex.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // duration 1024
        let moov = bx(
            b"moov",
            &[
                bx(b"trak", &trak_body),
                bx(b"mvex", &full_box(b"trex", 0, 0, &trex)),
            ]
            .concat(),
        );
        // trun: data offset, per-sample sizes, 3 samples.
        let mut trun = 3u32.to_be_bytes().to_vec();
        trun.extend_from_slice(&0u32.to_be_bytes()); // patched below
        for size in [5u32, 6, 7] {
            trun.extend_from_slice(&size.to_be_bytes());
        }
        let tfhd = full_box(b"tfhd", 0, 0x2_0000, &1u32.to_be_bytes());
        let build = |off: u32| {
            let mut t = trun.clone();
            t[4..8].copy_from_slice(&off.to_be_bytes());
            bx(
                b"moof",
                &bx(
                    b"traf",
                    &[tfhd.clone(), full_box(b"trun", 0, 0x201, &t)].concat(),
                ),
            )
        };
        let moof_len = build(0).len() as u32;
        let moof = build(moof_len + 8);
        let data: Vec<u8> = (0..18).collect();
        let file = [bx(b"ftyp", b"dash\0\0\0\0"), moov, moof, bx(b"mdat", &data)].concat();
        std::fs::write(path, &file).unwrap();
        file
    }

    fn sample_bytes(path: &Path, s: &Sample) -> Vec<u8> {
        let mut f = File::open(path).unwrap();
        f.seek(SeekFrom::Start(s.offset)).unwrap();
        let mut v = vec![0; s.size as usize];
        f.read_exact(&mut v).unwrap();
        v
    }

    #[test]
    fn reads_fragmented_samples() {
        let path = temp("frag.m4a");
        let file = fragmented_audio(&path);
        let tracks = read_tracks(&path, 0).unwrap();
        assert_eq!(tracks.len(), 1);
        let s = &tracks[0].samples;
        assert_eq!(s.iter().map(|s| s.size).collect::<Vec<_>>(), [5, 6, 7]);
        assert_eq!(
            s.iter().map(|s| s.duration).collect::<Vec<_>>(),
            [1024, 1024, 1024]
        );
        let mdat_at = file.len() as u64 - 18;
        assert_eq!(s[0].offset, mdat_at);
        assert_eq!(s[2].offset, mdat_at + 11);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn joins_a_video_file_and_a_fragmented_audio_file() {
        let clip = Path::new("tests/fixtures/test-pattern.mp4");
        let audio = temp("audio.m4a");
        fragmented_audio(&audio);
        let joined = temp("joined.mp4");
        // Either order works; the video track comes first in the result.
        join(&audio, clip, &joined).unwrap();
        let back = read_tracks(&joined, 0).unwrap();
        assert_eq!(back.len(), 2);
        assert!(back[0].is_video() && back[1].is_audio());
        let video = read_tracks(clip, 0).unwrap().remove(0);
        let sound = read_tracks(&audio, 0).unwrap().remove(0);
        for (got, want, from) in [
            (&back[0], &video, clip),
            (&back[1], &sound, audio.as_path()),
        ] {
            assert_eq!(got.samples.len(), want.samples.len());
            assert_eq!(got.duration(), want.duration());
            assert_eq!(got.timescale, want.timescale);
            assert_eq!(got.stsd, want.stsd);
            for (x, y) in got.samples.iter().zip(&want.samples) {
                assert_eq!(sample_bytes(&joined, x), sample_bytes(from, y));
                assert_eq!((x.sync, x.cts, x.duration), (y.sync, y.cts, y.duration));
            }
        }
        // Plain MP4 with the index first, so it opens and seeks quickly.
        let head = std::fs::read(&joined).unwrap();
        assert_eq!(&head[4..8], b"ftyp");
        assert_eq!(&head[36..40], b"moov");
    }
}
