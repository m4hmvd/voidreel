# voidreel

<p align="center"><img src="assets/icon-1024.png" width="128" alt="voidreel logo"></p>

<p align="center">
  A small, fast video player for Windows, built with Rust and <a href="https://github.com/anomalyco/rune">Rune</a>.<br>
  <a href="https://github.com/m4hmvd/voidreel/releases/latest"><b>Download the latest release</b></a>
</p>

![voidreel playing a video](docs/screenshots/player.png)

| | |
| --- | --- |
| ![Start screen](docs/screenshots/home.png) | ![Library](docs/screenshots/library.png) |
| ![Play queue](docs/screenshots/queue.png) | ![Settings](docs/screenshots/settings.png) |
| ![The library in a light theme](docs/screenshots/theme.png) | ![Installer](docs/screenshots/setup.png) |

<sub>Screenshots show the Blender Foundation's open movies <i>Sintel</i>, <i>Big Buck Bunny</i> and <i>Elephants Dream</i> (© Blender Foundation, <a href="https://creativecommons.org/licenses/by/3.0/">CC BY 3.0</a>).</sub>

<sub>Films in the screenshots: <i>Sintel</i>, <i>Big Buck Bunny</i> and <i>Elephants Dream</i>, © Blender Foundation, <a href="https://creativecommons.org/licenses/by/3.0/">CC BY 3.0</a>, from <a href="https://download.blender.org/">download.blender.org</a>.</sub>

## Install

Download `voidreel-<version>-setup.exe` from [Releases](https://github.com/m4hmvd/voidreel/releases/latest) and run it. It installs for your user only, with no admin rights needed. Or take `voidreel-<version>-portable.zip`, unzip it and run `voidreel.exe`. The files aren't code-signed yet, so Windows SmartScreen may warn the first time: choose **More info → Run anyway**.

## Using it

A small, fast video player for Windows. Open videos with **Open video**, drop files or a folder anywhere in the window, or pass paths to `voidreel.exe`. Several files, or a folder, become a play queue that continues on its own. The video starts with sound. Click the picture to pause or resume. The controls float over the bottom of the video. While the video plays they fade away after a moment, in a window or in fullscreen, and moving the pointer brings them back.

voidreel plays local files on Windows x64 through Rune and Windows Media Foundation. It plays MP4 files with H.264 video and AAC audio best. Other formats depend on the codecs installed on your PC. Windows N editions may need Microsoft's Media Feature Pack.

- **Library:** add the folders where you keep videos (from the start screen, the folder button on the library page, or by dropping folders on it). voidreel finds every video inside them, up to eight folders deep, each time it starts. It shows them as a grid of posters with lengths and an amber line for how far you've watched, folder by folder as they are on disk: each folder is a tile with a poster from a video inside and how many videos it holds, and clicking it opens it. The path bar above the grid (Library › Movies › Marvel) goes back to any folder above, and Esc goes up one. **Play folder** plays everything in the open folder and the folders inside it, in the order shown. Switch to **All videos** for one grid of every video; a search always looks through the whole library. Sort by newest, name (Episode 2 before Episode 10), length or size; folders sort the same way and come first. Click a poster to play it, with the videos around it, in the order shown, as the queue. Ctrl+L shows or hides the library while a video is open.
- **Resume:** reopening a video longer than a minute continues where you stopped. Press Home to start over.
- **Subtitles:** a `.srt`, `.vtt` or `.ass` file with the same name as the video loads automatically. You can also drop one on the window or add it from the audio and subtitles menu, then shift its timing and change its size there.
- **Audio tracks and sync:** a video with more than one audio track (a dubbed film, anime with Japanese and English) lists them in the audio and subtitles menu by language. Pick one and it plays from the same moment; voidreel remembers the language and picks that track in the next video that has it. When sound and picture are out of step, Ctrl+J and Ctrl+K (or the menu) move the sound 50 ms earlier or later, up to 2 seconds either way.
- **Hover preview:** hovering over the timeline shows the frame at that point.
- **Remembered settings:** volume, mute, subtitle size, repeat, shuffle and the last eight files (listed on the start screen) carry over between launches. They're saved in `%APPDATA%\voidreel\prefs.json`.
- **Themes:** 47 color themes from OpenCode (Dracula, Catppuccin, Gruvbox, Nord, Tokyonight, Solarized and the rest), each in a light and a dark version. Pick one under Settings → Appearance, and choose whether it follows Windows' light/dark setting or stays light or dark.
- **Settings:** Ctrl+, or the gear in the title bar opens them: appearance, playback (resume, play the next video, keep the screen on, skip length, sound output), subtitles (load matching files, size), the library's folders, every keyboard shortcut, and credits.
- **Title bar:** voidreel draws its own title bar in the theme's colors, like OpenCode's: library and queue buttons, where you are (Home, Library, Settings or the file name), open and settings buttons, then the Windows minimize, maximize and close buttons. Drag it to move the window; double-click it to maximize. It hides in fullscreen.
- **Save frame:** Ctrl+S saves the current frame as a PNG in `Pictures\voidreel`.
- **Playlists:** open `.m3u` and `.m3u8` playlist files like videos (Open video, drop, or the folder button in the queue). Relative paths, `file:///` addresses and links all work. The save button in the queue writes the queue as an `.m3u8` playlist. Drag a queue row by its grip to reorder it, and remove rows with ×. A link ending in `.m3u8` is a live stream, not a playlist, and plays as a link. Playlist entries on other computers (`\\server\share`) are skipped unless the playlist itself is on one.
- **Picture:** the Picture menu sets the fit, turns the picture a quarter left or right, mirrors it, and zooms up to 400%. Ctrl+wheel also zooms; drag a zoomed picture to move it. **Adjust colour…** changes brightness, contrast, saturation and hue. Turn, mirror and zoom reset for each video; colour stays until you reset it.
- **Bookmarks and go to time:** Ctrl+B bookmarks the current moment. Bookmarks show as ticks on the timeline and are kept per video. The bookmark button lists them, and its box takes a time like `1:23`, `1:02:03` or `50%` (Ctrl+G opens it).
- **Sleep timer:** in the speed menu, pause in 15, 30 or 60 minutes (the sound fades out over the last ten seconds) or at the end of the current video.
- **Sound output:** Settings → Playback lists your speakers and headphones; pick one, or follow Windows.

| Action | Keys |
| --- | --- |
| Open videos | Ctrl+O |
| Play, pause or replay | Space or K |
| Skip 5 / 10 / 30 seconds | Left / Right, J / L, Shift+Left / Right |
| Jump to 0–90% | 0–9 |
| Start / end | Home / End |
| Step one frame (pauses) | , / . |
| Slower / faster / normal speed | [ / ] / \ |
| Change volume | Up / Down |
| Mute or restore sound | M |
| Cycle subtitles | S |
| Subtitles earlier / later by 0.1 s | Z / X |
| Cycle picture fit (Fit, Fill, Stretch, 16:9, 4:3, 21:9) | A |
| Set loop start, loop end, clear loop | B |
| Next / previous video | N / P, or the media keys |
| Show or hide the library | Ctrl+L |
| Go to the start page | Ctrl+H |
| Open a link | Ctrl+U |
| Mini player | Ctrl+M |
| Keep the window on top | Ctrl+T |
| Settings | Ctrl+, |
| Show the queue | Q |
| Repeat off / all / one | R |
| Shuffle | H |
| Video details | I |
| Save frame | Ctrl+S |
| Go to time | Ctrl+G |
| Bookmark this moment | Ctrl+B |
| Previous / next bookmark | Ctrl+Left / Ctrl+Right |
| Sound earlier / later | Ctrl+J / Ctrl+K |
| Turn the picture right / left | Ctrl+R / Ctrl+Shift+R |
| Zoom in / out / reset | Ctrl+= / Ctrl+- / Ctrl+0, or Ctrl+wheel |
| Toggle fullscreen | F |
| Close a menu or panel, leave fullscreen, go up a library folder | Esc |

Use Tab and Shift+Tab to move between controls. Drag the timeline to preview nearby keyframes, then release to seek.

## Links, streams and downloads

Ctrl+U (or "Open a link" on the start screen) opens a link. **Play** streams it; **Download** saves
it to `Downloads\voidreel` (Settings › Library › Save downloads in), with progress in the corner
of the window and Play / Show in folder when it's done. Links to a video file or a stream play
directly. YouTube, TikTok, Instagram, X, Facebook, Reddit, Vimeo and the other sites
[yt-dlp](https://github.com/yt-dlp/yt-dlp) supports go through yt-dlp: voidreel uses one on
`PATH`, or "Get yt-dlp" in the link window fetches the latest `yt-dlp.exe` from its GitHub
releases into `%APPDATA%\voidreel\data\bin`. Sites like YouTube send picture and sound
as two files; voidreel fetches the H.264 video and AAC sound and joins them itself
(`src/mp4mux.rs`, no re-encoding), so FFmpeg isn't needed. With [FFmpeg](https://ffmpeg.org) on
`PATH`, yt-dlp joins the best streams of any kind instead.
`VOIDREEL_YTDLP` points voidreel at another yt-dlp (the tests use a stand-in script).

Only download videos you have the right to keep.

## Languages

The interface speaks English, Arabic (right to left), Chinese (Simplified), Spanish, French,
German, Portuguese, Russian, Japanese and Turkish. It follows the Windows language unless you
pick one in Settings › Appearance. Arabic, Chinese and Japanese text use the fonts Windows ships
(Segoe UI, Microsoft YaHei UI, Yu Gothic UI). The player controls stay left to right in every
language.

To change or add a translation, edit `tools/i18n/<language>.txt` (one numbered line per English
string in `tools/i18n/en.txt`) and run `python -P tools/gen_i18n.py`, which checks the
numbering and `{placeholders}` and writes `src/i18n/tables.rs`. Code marks text for translation
with `t("…")`, or `tf("… {name} …", &[("name", &value)])` when it has values in it.

## Mini player and always on top

Ctrl+M shrinks the window into a small player in the bottom-right corner that stays above other
windows; Ctrl+M or Esc brings it back. Ctrl+T, the pin in the title bar or Settings › Playback keeps
the normal window on top. Rune has no always-on-top on Windows, so `src/window.rs` calls Win32
directly; it is the only place in voidreel that uses `unsafe`.

## Library cache and Continue watching

Posters and lengths are cached as PNG files in `%LOCALAPPDATA%\voidreel\cache\posters`, so the
library opens without decoding every video again. Videos you stopped partway through appear in a
Continue watching row above the library.

## Crash log

If voidreel crashes, it writes `crash.txt` to its logs folder and says so at the next start;
Settings › About then opens it. Nothing is sent anywhere.

## Release and installer

```powershell
python -P tools/release.py
```

builds the release and puts these in `dist\`:

- `voidreel-<version>-setup.exe`: the installer. It's voidreel itself with a short footer, so
  its window has voidreel's look, theme, logo and languages. It installs for the current user
  without admin rights into `%LOCALAPPDATA%\Programs\voidreel`, adds a Start menu shortcut (and
  a desktop one if wanted), an Apps & features entry, and "Open with" for video files, using
  Rune's per-user installer (`rune-update`). Running it again updates voidreel in place.
- `voidreel-<version>-portable.zip`: voidreel.exe alone, to run without installing.
- `SHA256SUMS.txt`.

Removing voidreel from Settings › Apps runs `voidreel.exe --uninstall`, which shows a matching
window and can also delete settings and the library. Preview the windows without installing:
`$env:VOIDREEL_SETUP="install"; voidreel --snap setup.png --scene done` (scenes: `working`,
`done`, `failed`, `update`, `remove`, `removed`, `arabic`). The files aren't code-signed yet, so
Windows SmartScreen warns on first run.

## Project layout

```text
src/              the app
  main.rs         state, startup, shortcuts
  ui.rs, ui/      player view, library, settings, setup window, icons
  setup.rs        installer and uninstaller logic
  download.rs     yt-dlp downloads; mp4mux.rs joins video and audio
  playlist.rs     .m3u / .m3u8 reading and writing
  picture.rs      colour adjustments, turn, mirror, zoom and pan
  i18n/tables.rs  translations (generated)   themes.rs  themes (generated)
assets/           logo, app icon (voidreel.ico), fonts
tests/fixtures/   test clip and a fake yt-dlp used by the tests
docs/screenshots/ README images, made by voidreel (see Screenshots)
tools/            release, icon, theme and translation scripts
  i18n/           en.txt plus one file per language, new.json for new strings
vendor/           patched rune-media-av (see below)
dist/             release output from tools/release.py (not tracked)
```

## Build and test

Install stable Rust for `x86_64-pc-windows-msvc`, Visual Studio C++ Build Tools and the Windows SDK. Cargo downloads the pinned [Rune](https://github.com/anomalyco/rune) revision on the first build.

```powershell
cargo build --release --locked
.\target\release\voidreel.exe "C:\Videos\example.mp4"
```

The executable runs on its own; nothing else needs to be installed. To run the checks:

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo run --locked -- --snap target/player.png --tree target/player.json --at 1 tests/fixtures/test-pattern.mp4
cargo run --locked -- --snap target/queue.png --scene queue --at 1 tests/fixtures/test-pattern.mp4 tests/fixtures/test-pattern.mp4
```

The scenes are `queue`, `speed`, `subtitles`, `picture`, `info`, `library`, `library-folder` (inside the library's `Blender` folder) and `folders`. The library scenes show the folders saved in the settings file. Set `RUNE_PREFS_DIR` to keep a test library apart from your real one.

## Screenshots

The images in `docs/screenshots` are rendered by voidreel itself (debug builds only, which is what
`cargo run` makes). `VOIDREEL_CLEAN=1` starts from default settings and an empty history without
touching your own, and `VOIDREEL_LIBRARY` picks the library folder:

```powershell
$env:VOIDREEL_CLEAN = "1"
cargo run -- --snap docs/screenshots/player.png --size 1100x500 --at 25 --scene cinema "Sintel (trailer).mp4"
cargo run -- --snap docs/screenshots/queue.png --size 1100x620 --at 16 --scene queue "Big Buck Bunny (trailer).mov" "Sintel (trailer).mp4" "Elephants Dream.mov"
cargo run -- --snap docs/screenshots/home.png --size 1100x700 --at 1
cargo run -- --snap docs/screenshots/settings.png --size 1100x700 --at 1 --scene settings
$env:VOIDREEL_LIBRARY = "<folder with the three films>"
cargo run -- --snap docs/screenshots/library.png --size 900x345 --at 20 --scene library
cargo run -- --snap docs/screenshots/theme.png --size 900x345 --at 20 --scene light-library
$env:VOIDREEL_SETUP = "install"
cargo run -- --snap docs/screenshots/setup.png --at 1
```

Posters are made in the background, so run the library ones again until every tile has one.

## Patched Rune media crate

`vendor/rune-media-av` is Rune's media crate with these changes on Windows: sound keeps playing at speeds other than 1x, time-stretched so voices keep their pitch (upstream mutes it); 5.1 and 7.1 sound is mixed down to stereo (upstream plays those videos silent); and a video's audio tracks can be listed and picked, and its sound delayed or advanced (upstream plays the first track, in step). `vendor/rune-media-av/PATCHES.md` says what changed and how to drop the patch.

## Logo

`assets/logo-source.webp` is the logo exactly as it was sent (light gray on transparency). `tools/make_icon.py` redraws its edges at 4096 px and generates `assets/logo.png` (white), `assets/logo-active.png` (amber play triangle), `assets/logo-mark.png` (small), `assets/icon-1024.png` and `assets/voidreel.ico`. The icon has ten sizes from 16 to 256 px, and the three smallest drop the film-strip holes so they stay readable:

```powershell
python -P tools\make_icon.py
```

`tests/fixtures/test-pattern.mp4` is a silent, solid-color H.264 clip used by the UI tests. It isn't included in the executable.

## Fonts

The interface uses [Inter](https://rsms.me/inter/) for text and OpenMono for the wordmark and timecode. Both are embedded in the executable and licensed under the SIL Open Font License 1.1. See `assets/fonts/Inter-OFL.txt` and `assets/fonts/OpenMono-OFL.txt`.

## Themes

`src/themes.rs` is generated from OpenCode's desktop themes file (`packages/desktop/apps/desktop/assets/themes.json` in https://github.com/anomalyco/opencode, MIT License, Copyright (c) 2025 opencode) by `tools/gen_themes.py`:

```powershell
python -I tools\gen_themes.py path\to\themes.json src\themes.rs
```

Snapshot scenes for them: `settings`, `settings-playback`, `light` and `dracula`.
