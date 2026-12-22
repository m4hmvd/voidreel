//! The library: every video under the watched folders, found and described on a background
//! thread, then searched and sorted for the grid. Posters and lengths are cached on disk, so a
//! library opens at once after the first scan.

use crate::i18n::t;
use crate::queue::is_video;
use rune::{MediaInfo, Pixels, ThumbnailPrecision, Thumbnails, Waker};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::UNIX_EPOCH,
};

/// How deep a scan goes below a watched folder, and how many videos it takes at most.
const MAX_DEPTH: usize = 8;
const MAX_FILES: usize = 20_000;
/// Longest side of a poster, in pixels.
const POSTER_PX: u32 = 360;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Sort {
    #[default]
    Newest,
    Name,
    Longest,
    Largest,
}

impl Sort {
    pub(crate) const ALL: [Sort; 4] = [Sort::Newest, Sort::Name, Sort::Longest, Sort::Largest];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Sort::Newest => t("Newest"),
            Sort::Name => t("Name"),
            Sort::Longest => t("Longest"),
            Sort::Largest => t("Largest"),
        }
    }

    pub(crate) fn code(self) -> u64 {
        self as u64
    }

    pub(crate) fn from_code(code: u64) -> Self {
        Self::ALL.get(code as usize).copied().unwrap_or_default()
    }
}

pub(crate) struct Entry {
    pub path: PathBuf,
    pub name: String,
    /// The folder it is in, relative to its watched folder ("" at the top).
    pub folder: String,
    pub size: u64,
    /// Seconds since 1970 of the last change.
    pub modified: u64,
    pub duration: Option<f64>,
    pub poster: Option<Pixels>,
}

enum Message {
    Found(Vec<Entry>),
    Described {
        path: PathBuf,
        duration: Option<f64>,
        poster: Option<Pixels>,
    },
    Done,
}

#[derive(Default)]
pub(crate) struct Library {
    pub folders: Vec<PathBuf>,
    pub entries: Vec<Entry>,
    /// Indices into `entries` that match the search, in the chosen order.
    pub shown: Vec<usize>,
    pub sort: Sort,
    pub query: String,
    pub scanning: bool,
    /// How many videos have a length and a poster so far.
    pub described: usize,
    /// Bumped whenever `shown` changes, so the grid knows to re-key its tiles.
    pub version: u64,
    /// Where posters are cached; `None` decodes every poster each time.
    pub cache: Option<PathBuf>,
    rx: Option<mpsc::Receiver<Message>>,
    cancel: Option<Arc<AtomicBool>>,
}

impl Library {
    /// Starts over: finds every video under the folders, then describes them one at a time,
    /// newest first. A scan already running is stopped.
    pub(crate) fn rescan(&mut self, waker: Option<Waker>) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.entries.clear();
        self.described = 0;
        self.refresh();
        if self.folders.is_empty() {
            self.scanning = false;
            self.rx = None;
            return;
        }
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let folders = self.folders.clone();
        let cache = self.cache.clone();
        let stop = cancel.clone();
        std::thread::Builder::new()
            .name("voidreel-library".into())
            .spawn(move || scan(&folders, cache.as_deref(), &tx, &stop, waker))
            .ok();
        self.rx = Some(rx);
        self.cancel = Some(cancel);
        self.scanning = true;
    }

    /// Takes in what the scan has found since the last call. Returns whether anything changed.
    pub(crate) fn receive(&mut self) -> bool {
        let Some(rx) = &self.rx else { return false };
        let mut changed = false;
        let mut found = false;
        while let Ok(message) = rx.try_recv() {
            changed = true;
            match message {
                Message::Found(entries) => {
                    self.entries.extend(entries);
                    found = true;
                }
                Message::Described {
                    path,
                    duration,
                    poster,
                } => {
                    if let Some(entry) = self.entries.iter_mut().find(|e| e.path == path) {
                        entry.duration = duration;
                        entry.poster = poster;
                    }
                    self.described += 1;
                }
                Message::Done => {
                    self.scanning = false;
                    self.cancel = None;
                }
            }
        }
        if !self.scanning {
            self.rx = None;
        }
        // Lengths change the order only when sorting by length.
        if found || (changed && self.sort == Sort::Longest) {
            self.refresh();
        }
        changed
    }

    pub(crate) fn set_query(&mut self, query: &str) {
        if query != self.query {
            self.query = query.to_owned();
            self.refresh();
        }
    }

    pub(crate) fn set_sort(&mut self, sort: Sort) {
        self.sort = sort;
        self.refresh();
    }

    /// Recomputes `shown` from the search and sort.
    pub(crate) fn refresh(&mut self) {
        let words: Vec<String> = self
            .query
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let entries = &self.entries;
        let mut shown: Vec<usize> = (0..entries.len())
            .filter(|&i| {
                let hay = format!("{} {}", entries[i].name, entries[i].folder).to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect();
        let name = |i: &usize| entries[*i].name.to_lowercase();
        match self.sort {
            Sort::Newest => shown.sort_by(|a, b| entries[*b].modified.cmp(&entries[*a].modified)),
            Sort::Name => shown.sort_by_key(name),
            Sort::Longest => shown.sort_by(|a, b| {
                let (x, y) = (entries[*a].duration, entries[*b].duration);
                y.unwrap_or(-1.0).total_cmp(&x.unwrap_or(-1.0))
            }),
            Sort::Largest => shown.sort_by(|a, b| entries[*b].size.cmp(&entries[*a].size)),
        }
        self.shown = shown;
        self.version = self.version.wrapping_add(1);
    }
}

/// Every video under `root`, with what the file system says about it.
pub(crate) fn find(root: &Path, stop: &AtomicBool) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut dirs = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = dirs.pop() {
        if stop.load(Ordering::Relaxed) || out.len() >= MAX_FILES {
            break;
        }
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten() {
            let path = item.path();
            let hidden = item.file_name().to_string_lossy().starts_with(['.', '$']);
            let Ok(meta) = item.metadata() else { continue };
            if meta.is_dir() {
                if !hidden && depth < MAX_DEPTH {
                    dirs.push((path, depth + 1));
                }
            } else if meta.is_file() && is_video(&path) {
                let folder = path
                    .parent()
                    .and_then(|p| p.strip_prefix(root).ok())
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                out.push(Entry {
                    name: path
                        .file_stem()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    folder,
                    size: meta.len(),
                    modified: meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_secs()),
                    duration: None,
                    poster: None,
                    path,
                });
            }
        }
    }
    out
}

fn scan(
    folders: &[PathBuf],
    cache: Option<&Path>,
    tx: &mpsc::Sender<Message>,
    stop: &AtomicBool,
    waker: Option<Waker>,
) {
    let wake = || {
        if let Some(w) = &waker {
            w();
        }
    };
    let mut todo: Vec<(PathBuf, u64, u64)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for folder in folders {
        let mut found = find(folder, stop);
        found.retain(|e| seen.insert(e.path.clone()));
        todo.extend(found.iter().map(|e| (e.path.clone(), e.modified, e.size)));
        if tx.send(Message::Found(found)).is_err() {
            return;
        }
        wake();
    }
    // Cached ones first, so the grid fills at once; then the rest, newest first.
    let file = |path: &Path, modified: u64, size: u64| {
        cache.map(|dir| poster_file(dir, path, modified, size))
    };
    todo.sort_by_key(|(path, modified, size)| {
        let cached = file(path, *modified, *size).is_some_and(|f| f.exists());
        (!cached, std::cmp::Reverse(*modified))
    });
    for (path, modified, size) in todo {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let cached = file(&path, modified, size);
        let (duration, poster) = match cached.as_deref().and_then(read_cached) {
            Some(hit) => hit,
            None => {
                let fresh = describe(&path);
                if let (Some(f), (Some(d), Some(p))) = (&cached, &fresh) {
                    write_cached(f, *d, p);
                }
                fresh
            }
        };
        if tx
            .send(Message::Described {
                path,
                duration,
                poster,
            })
            .is_err()
        {
            return;
        }
        wake();
    }
    let _ = tx.send(Message::Done);
    wake();
}

/// FNV-1a: a hash that stays the same across Rust versions, for cache file names.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The cache file for a video: a new name whenever the file changes.
pub(crate) fn poster_file(dir: &Path, path: &Path, modified: u64, size: u64) -> PathBuf {
    let key = format!("{}|{modified}|{size}", path.to_string_lossy());
    dir.join(format!("{:016x}.png", fnv(key.as_bytes())))
}

/// A cached poster and the video's length (kept in the PNG's text).
fn read_cached(file: &Path) -> Option<(Option<f64>, Option<Pixels>)> {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(file).ok()?));
    let mut reader = decoder.read_info().ok()?;
    let duration = reader
        .info()
        .uncompressed_latin1_text
        .iter()
        .find(|t| t.keyword == "duration")
        .and_then(|t| t.text.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0)?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buf).ok()?;
    if frame.color_type != png::ColorType::Rgba || frame.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buf.truncate(frame.buffer_size());
    Some((
        Some(duration),
        Some(Pixels::from_rgba(frame.width, frame.height, buf)),
    ))
}

fn write_cached(file: &Path, duration: f64, poster: &Pixels) {
    let Some((w, h, rgba)) = poster.to_rgba() else {
        return;
    };
    let write = || -> Option<()> {
        std::fs::create_dir_all(file.parent()?).ok()?;
        let part = file.with_extension("part");
        let mut encoder = png::Encoder::new(
            std::io::BufWriter::new(std::fs::File::create(&part).ok()?),
            w,
            h,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .add_text_chunk("duration".into(), duration.to_string())
            .ok()?;
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
        writer.finish().ok()?;
        std::fs::rename(&part, file).ok()
    };
    let _ = write();
}

/// A video's length, and a poster: of the frames 10%, 30%, 50% and 70% of the way in, the
/// busiest, so a title card, a fade to black or a blank frame doesn't become the poster.
fn describe(path: &Path) -> (Option<f64>, Option<Pixels>) {
    let duration = MediaInfo::probe(path)
        .ok()
        .and_then(|info| info.duration)
        .filter(|d| d.is_finite() && *d > 0.0);
    let times: Vec<f64> = match duration {
        Some(d) => [0.1, 0.3, 0.5, 0.7]
            .iter()
            .map(|f| (d * f).min(120.0 + 240.0 * f))
            .collect(),
        None => vec![1.0],
    };
    let strip = Thumbnails::request(path)
        .times(times.iter().copied())
        .max_size(POSTER_PX)
        .precision(ThumbnailPrecision::NearestKeyframe)
        .start();
    strip.wait();
    let poster = (0..times.len())
        .filter_map(|i| strip.frame(i))
        .filter(|f| f.is_ready())
        .map(|f| f.pixels().clone())
        .map(|px| (busyness(&px), px))
        // The first of equally busy frames, so a still video keeps its earliest one.
        .fold(None::<(f32, Pixels)>, |best, (score, px)| match best {
            Some((top, _)) if top >= score => best,
            _ => Some((score, px)),
        })
        .map(|(_, px)| px);
    (duration, poster)
}

/// How much a frame has going on: the spread of its brightness, scaled down by how much of it is
/// one flat shade. A title card (mostly background) or a black frame scores near 0.
fn busyness(px: &Pixels) -> f32 {
    px.to_rgba().map_or(0.0, |(_, _, rgba)| spread(&rgba))
}

fn spread(rgba: &[u8]) -> f32 {
    // Every 7th pixel is plenty for a 400 px poster.
    let luma: Vec<f32> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .step_by(7)
        .map(|p| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32)
        .collect();
    if luma.is_empty() {
        return 0.0;
    }
    let n = luma.len() as f32;
    let mean = luma.iter().sum::<f32>() / n;
    let deviation = (luma.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / n).sqrt();
    let mut shades = [0u32; 16];
    for l in &luma {
        shades[(*l as usize / 16).min(15)] += 1;
    }
    let flat = *shades.iter().max().unwrap_or(&0) as f32 / n;
    deviation * (1.0 - flat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_frame_beats_a_title_card() {
        let flat: Vec<u8> = [250, 250, 250, 255].repeat(400);
        // A white card with a line of blue text across a tenth of it.
        let card: Vec<u8> = (0..400)
            .flat_map(|i| {
                if i % 10 == 0 {
                    [20, 160, 230, 255]
                } else {
                    [255; 4]
                }
            })
            .collect();
        // Black and white stripes, 3 pixels wide (so every 7th pixel still sees both).
        let busy: Vec<u8> = (0..400)
            .flat_map(|i| {
                if i / 3 % 2 == 0 {
                    [0, 0, 0, 255]
                } else {
                    [255; 4]
                }
            })
            .collect();
        assert!(spread(&flat) < 1.0);
        assert!(spread(&busy) > 50.0);
        assert!(spread(&card) < spread(&busy) / 3.0);
    }

    fn entry(name: &str, folder: &str, size: u64, modified: u64, duration: f64) -> Entry {
        Entry {
            path: PathBuf::from(format!("{folder}/{name}.mp4")),
            name: name.into(),
            folder: folder.into(),
            size,
            modified,
            duration: Some(duration),
            poster: None,
        }
    }

    fn sample() -> Library {
        let mut lib = Library {
            entries: vec![
                entry("Beta", "Shows", 30, 2, 100.0),
                entry("alpha", "Films", 10, 3, 300.0),
                entry("Gamma", "Films/Old", 20, 1, 200.0),
            ],
            ..Library::default()
        };
        lib.refresh();
        lib
    }

    #[test]
    fn sorts_every_way() {
        let mut lib = sample();
        assert_eq!(lib.shown, vec![1, 0, 2]);
        lib.set_sort(Sort::Name);
        assert_eq!(lib.shown, vec![1, 0, 2]);
        lib.set_sort(Sort::Longest);
        assert_eq!(lib.shown, vec![1, 2, 0]);
        lib.set_sort(Sort::Largest);
        assert_eq!(lib.shown, vec![0, 2, 1]);
        assert_eq!(Sort::from_code(Sort::Largest.code()), Sort::Largest);
    }

    #[test]
    fn search_matches_all_words_in_name_or_folder() {
        let mut lib = sample();
        lib.set_query("films");
        assert_eq!(lib.shown.len(), 2);
        lib.set_query("FILMS gam");
        assert_eq!(lib.shown, vec![2]);
        lib.set_query("nothing");
        assert!(lib.shown.is_empty());
        lib.set_query("");
        assert_eq!(lib.shown.len(), 3);
    }

    #[test]
    fn scans_a_folder_and_describes_its_videos() {
        let mut lib = Library {
            folders: vec![PathBuf::from("tests/fixtures")],
            ..Library::default()
        };
        lib.rescan(None);
        for _ in 0..400 {
            lib.receive();
            if !lib.scanning {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(!lib.scanning, "the scan finishes");
        assert_eq!(lib.entries.len(), 1);
        let clip = &lib.entries[0];
        assert_eq!(clip.name, "test-pattern");
        assert!(clip.duration.is_some_and(|d| (d - 12.0).abs() < 0.5));
        assert!(clip.poster.is_some());
    }

    #[test]
    fn posters_are_cached_and_read_back() {
        let dir = std::env::temp_dir().join(format!("voidreel-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let clip = Path::new("tests/fixtures/test-pattern.mp4");
        let file = poster_file(&dir, clip, 1, 2);
        assert_ne!(
            file,
            poster_file(&dir, clip, 1, 3),
            "a changed file gets a new poster"
        );
        let (duration, poster) = describe(clip);
        write_cached(&file, duration.unwrap(), poster.as_ref().unwrap());
        let (d, p) = read_cached(&file).expect("cached");
        assert_eq!(d, duration);
        assert_eq!(p.unwrap().size(), poster.unwrap().size());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
