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

/// How the library lays out its videos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum View {
    /// Folder by folder, as they are on disk.
    #[default]
    Folders,
    /// Every video in one grid.
    All,
}

impl View {
    pub(crate) fn code(self) -> u64 {
        self as u64
    }

    pub(crate) fn from_code(code: u64) -> Self {
        if code == 1 { View::All } else { View::Folders }
    }
}

/// A folder inside the library: which watched folder, then the names down to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place {
    pub root: usize,
    pub path: Vec<String>,
}

/// A folder shown as a tile: its name, where it leads, and the videos anywhere under it.
pub(crate) struct Folder {
    pub name: String,
    pub place: Place,
    pub count: usize,
    /// The first few videos under it in the chosen order, for its poster.
    pub samples: Vec<usize>,
}

pub(crate) struct Entry {
    pub path: PathBuf,
    /// Which watched folder it was found in.
    pub root: usize,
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
    /// Indices into `entries` that match the search (in folder view: the videos in the open
    /// folder), in the chosen order.
    pub shown: Vec<usize>,
    /// In folder view: the folders inside the open one, shown before its videos.
    pub dirs: Vec<Folder>,
    pub view: View,
    /// The open folder in folder view; `None` is the top.
    pub place: Option<Place>,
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

    /// Recomputes `shown` (and `dirs`) from the search, sort, view and open folder.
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
        self.sort_videos(&mut shown);
        if self.browsing() {
            let (dirs, here) = self.listing(self.here().as_ref(), &shown);
            self.dirs = dirs;
            self.shown = here;
        } else {
            self.dirs.clear();
            self.shown = shown;
        }
        self.version = self.version.wrapping_add(1);
    }

    fn sort_videos(&self, list: &mut [usize]) {
        let entries = &self.entries;
        match self.sort {
            Sort::Newest => list.sort_by(|a, b| entries[*b].modified.cmp(&entries[*a].modified)),
            Sort::Name => list.sort_by(|a, b| natural_cmp(&entries[*a].name, &entries[*b].name)),
            Sort::Longest => list.sort_by(|a, b| {
                let (x, y) = (entries[*a].duration, entries[*b].duration);
                y.unwrap_or(-1.0).total_cmp(&x.unwrap_or(-1.0))
            }),
            Sort::Largest => list.sort_by(|a, b| entries[*b].size.cmp(&entries[*a].size)),
        }
    }

    /// Whether the grid shows folders: in folder view, with no search, and something watched.
    pub(crate) fn browsing(&self) -> bool {
        self.view == View::Folders && self.query.trim().is_empty() && !self.folders.is_empty()
    }

    /// The open folder. With one watched folder, the top is that folder's own contents.
    pub(crate) fn here(&self) -> Option<Place> {
        self.place.clone().or_else(|| {
            (self.folders.len() == 1).then(|| Place {
                root: 0,
                path: Vec::new(),
            })
        })
    }

    /// Whether the open folder is the top of the library.
    pub(crate) fn at_top(&self) -> bool {
        match &self.place {
            None => true,
            Some(p) => self.folders.len() == 1 && p.path.is_empty(),
        }
    }

    /// The folders and the videos directly in `place` (`None`: one folder per watched
    /// folder), from `sorted` videos already in the chosen order.
    fn listing(&self, place: Option<&Place>, sorted: &[usize]) -> (Vec<Folder>, Vec<usize>) {
        let entries = &self.entries;
        let mut groups: Vec<(String, Place, Vec<usize>)> = Vec::new();
        let mut here = Vec::new();
        let mut add = |name: &str, place: Place, i: usize| match groups
            .iter_mut()
            .find(|(n, ..)| n == name)
        {
            Some((.., members)) => members.push(i),
            None => groups.push((name.to_owned(), place, vec![i])),
        };
        match place {
            None => {
                for &i in sorted {
                    let root = entries[i].root;
                    let name = self
                        .folders
                        .get(root)
                        .and_then(|f| f.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| format!("{}", root + 1));
                    // Two watched folders with one name stay apart.
                    let key = format!("{name}\u{0}{root}");
                    add(
                        &key,
                        Place {
                            root,
                            path: Vec::new(),
                        },
                        i,
                    );
                }
                for (key, ..) in &mut groups {
                    key.truncate(key.find('\u{0}').unwrap_or(key.len()));
                }
            }
            Some(at) => {
                for &i in sorted.iter().filter(|&&i| entries[i].root == at.root) {
                    let parts = parts(&entries[i].folder);
                    if parts.len() < at.path.len() || parts[..at.path.len()] != at.path[..] {
                        continue;
                    }
                    match parts.get(at.path.len()) {
                        None => here.push(i),
                        Some(name) => {
                            let mut path = at.path.clone();
                            path.push((*name).to_owned());
                            add(
                                name,
                                Place {
                                    root: at.root,
                                    path,
                                },
                                i,
                            );
                        }
                    }
                }
            }
        }
        let total = |members: &[usize], f: &dyn Fn(&Entry) -> f64| -> f64 {
            members.iter().map(|&i| f(&entries[i])).sum()
        };
        match self.sort {
            Sort::Name => groups.sort_by(|a, b| natural_cmp(&a.0, &b.0)),
            Sort::Newest => groups
                .sort_by_key(|g| std::cmp::Reverse(g.2.iter().map(|&i| entries[i].modified).max())),
            Sort::Longest => groups.sort_by(|a, b| {
                let f = |e: &Entry| e.duration.unwrap_or(0.0);
                total(&b.2, &f).total_cmp(&total(&a.2, &f))
            }),
            Sort::Largest => groups.sort_by(|a, b| {
                let f = |e: &Entry| e.size as f64;
                total(&b.2, &f).total_cmp(&total(&a.2, &f))
            }),
        }
        let dirs = groups
            .into_iter()
            .map(|(name, place, members)| Folder {
                name,
                place,
                count: members.len(),
                samples: members.into_iter().take(8).collect(),
            })
            .collect();
        (dirs, here)
    }

    /// Opens the `at`-th folder tile.
    pub(crate) fn open_dir(&mut self, at: usize) {
        if let Some(dir) = self.dirs.get(at) {
            self.place = Some(dir.place.clone());
            self.refresh();
        }
    }

    /// Opens a folder from the path bar (`None`: the top).
    pub(crate) fn go_to(&mut self, place: Option<Place>) {
        self.place = place;
        self.refresh();
    }

    /// Goes up one folder. Returns false at the top.
    pub(crate) fn up(&mut self) -> bool {
        if !self.browsing() || self.at_top() {
            return false;
        }
        let Some(mut place) = self.place.take() else {
            return false;
        };
        if place.path.pop().is_some() && (self.folders.len() > 1 || !place.path.is_empty()) {
            self.place = Some(place);
        }
        self.refresh();
        true
    }

    /// The path bar: each step's name and where it leads, from the top.
    pub(crate) fn crumbs(&self) -> Vec<(String, Option<Place>)> {
        let mut out = vec![(t("Library").to_owned(), None)];
        let Some(here) = self.here() else { return out };
        if self.folders.len() > 1 {
            let name = self
                .folders
                .get(here.root)
                .and_then(|f| f.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push((
                name,
                Some(Place {
                    root: here.root,
                    path: Vec::new(),
                }),
            ));
        }
        for depth in 1..=here.path.len() {
            out.push((
                here.path[depth - 1].clone(),
                Some(Place {
                    root: here.root,
                    path: here.path[..depth].to_vec(),
                }),
            ));
        }
        out
    }

    /// Every video under the open folder, in the order the grid shows them: each folder in
    /// turn (and the folders inside it, the same way), then the videos in the folder itself.
    pub(crate) fn play_all(&self) -> Vec<usize> {
        let mut sorted: Vec<usize> = (0..self.entries.len()).collect();
        self.sort_videos(&mut sorted);
        let mut out = Vec::new();
        self.walk(self.here().as_ref(), &sorted, &mut out);
        out
    }

    fn walk(&self, place: Option<&Place>, sorted: &[usize], out: &mut Vec<usize>) {
        let (dirs, here) = self.listing(place, sorted);
        for dir in dirs {
            self.walk(Some(&dir.place), sorted, out);
        }
        out.extend(here);
    }
}

/// The folder names in an entry's relative folder.
fn parts(folder: &str) -> Vec<&str> {
    folder
        .split(['\\', '/'])
        .filter(|p| !p.is_empty())
        .collect()
}

/// Compares names the way people read them: case aside, and runs of digits by their value, so
/// "Episode 2" comes before "Episode 10".
pub(crate) fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |it: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(c) = it.peek().copied().filter(char::is_ascii_digit) {
                        digits.push(c);
                        it.next();
                    }
                    digits
                };
                let (m, n) = (take(&mut x), take(&mut y));
                let (m, n) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let order = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(c), Some(d)) => {
                let order = c.to_lowercase().cmp(d.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                x.next();
                y.next();
            }
        }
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
                    root: 0,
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
    for (root, folder) in folders.iter().enumerate() {
        let mut found = find(folder, stop);
        for e in &mut found {
            e.root = root;
        }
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
            root: 0,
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

    fn tree() -> Library {
        let mut lib = Library {
            folders: vec![PathBuf::from("Videos")],
            entries: vec![
                entry("Episode 10", "Anime/Season 1", 1, 1, 1.0),
                entry("Episode 2", "Anime/Season 1", 1, 1, 1.0),
                entry("Iron Man", "Marvel", 1, 5, 1.0),
                entry("random", "", 1, 2, 1.0),
                entry("Thor", "Marvel", 1, 4, 1.0),
                entry("Episode 1", "Anime\\Season 2", 1, 1, 1.0),
            ],
            sort: Sort::Name,
            ..Library::default()
        };
        lib.refresh();
        lib
    }

    fn names(lib: &Library, list: &[usize]) -> Vec<String> {
        list.iter().map(|&i| lib.entries[i].name.clone()).collect()
    }

    #[test]
    fn folder_view_walks_the_folders_on_disk() {
        let mut lib = tree();
        assert!(lib.at_top());
        let dirs: Vec<&str> = lib.dirs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(dirs, ["Anime", "Marvel"]);
        assert_eq!(lib.dirs[0].count, 3);
        assert_eq!(names(&lib, &lib.shown), ["random"]);
        lib.open_dir(0);
        let dirs: Vec<&str> = lib.dirs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(dirs, ["Season 1", "Season 2"], "both slashes split folders");
        assert!(lib.shown.is_empty());
        lib.open_dir(0);
        assert_eq!(names(&lib, &lib.shown), ["Episode 2", "Episode 10"]);
        let crumbs: Vec<String> = lib.crumbs().into_iter().map(|c| c.0).collect();
        assert_eq!(crumbs, ["Library", "Anime", "Season 1"]);
        assert!(lib.up());
        assert!(lib.up());
        assert!(lib.at_top());
        assert!(!lib.up());
        // A search, or the All videos view, shows every video.
        lib.set_query("episode");
        assert!(lib.dirs.is_empty());
        assert_eq!(lib.shown.len(), 3);
        lib.set_query("");
        lib.view = View::All;
        lib.refresh();
        assert_eq!(lib.shown.len(), 6);
    }

    #[test]
    fn play_all_follows_the_order_on_screen() {
        let mut lib = tree();
        assert_eq!(
            names(&lib, &lib.play_all()),
            [
                "Episode 2",
                "Episode 10",
                "Episode 1",
                "Iron Man",
                "Thor",
                "random"
            ]
        );
        lib.set_sort(Sort::Newest);
        let dirs: Vec<&str> = lib.dirs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            dirs,
            ["Marvel", "Anime"],
            "the folder with the newest video first"
        );
        lib.open_dir(0);
        assert_eq!(names(&lib, &lib.play_all()), ["Iron Man", "Thor"]);
    }

    #[test]
    fn several_watched_folders_start_as_folders() {
        let mut lib = tree();
        lib.folders.push(PathBuf::from("Other"));
        lib.entries.push(Entry {
            root: 1,
            ..entry("Clip", "", 1, 9, 1.0)
        });
        lib.refresh();
        let dirs: Vec<&str> = lib.dirs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(dirs, ["Other", "Videos"]);
        assert!(lib.shown.is_empty());
        lib.open_dir(1);
        assert_eq!(lib.crumbs().len(), 2);
        assert_eq!(names(&lib, &lib.shown), ["random"]);
        assert!(lib.up());
        assert!(lib.at_top());
        assert_eq!(lib.dirs.len(), 2);
    }

    #[test]
    fn names_sort_with_numbers_in_order() {
        let mut names = vec!["ep10", "Ep2", "ep1", "ep02b", "ep"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["ep", "ep1", "Ep2", "ep02b", "ep10"]);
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
