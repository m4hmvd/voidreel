use super::*;
use rune::{Env, Mods, Runtime};

const CLIP: &str = "tests/fixtures/test-pattern.mp4";

fn runtime(s: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(s, ui::view, size, Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.on_key = Some(on_key);
    rt
}

fn opened(size: (f32, f32)) -> Runtime<State> {
    let mut s = State::default();
    s.open(CLIP.into());
    let mut rt = runtime(s, size);
    rt.frame(0.0);
    rt.frame(0.1);
    rt
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.016);
}

fn press(rt: &mut Runtime<State>, text: &str) {
    rt.key(KeyEvent {
        key: Key::Text(text.into()),
        mods: Default::default(),
    });
    rt.frame(0.016);
}

fn key(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(0.016);
}

#[test]
fn scrubbing_and_skipping_while_paused_then_replay() {
    let mut rt = opened((800.0, 450.0));
    let p = rt.state.player.clone().unwrap();
    tap(&mut rt, "play");
    tap(&mut rt, "timeline");
    assert!((p.time() - 6.0).abs() < 0.1, "time {}", p.time());
    key(&mut rt, Key::Right, Mods::default());
    assert!((p.time() - 11.0).abs() < 0.1);
    assert!(!p.is_playing());
    tap(&mut rt, "play");
    for _ in 0..15 {
        rt.frame(0.1);
    }
    assert_eq!(p.state(), PlayerState::Ended);
    tap(&mut rt, "play");
    assert!(p.is_playing() && p.time() < 0.1);
}

#[test]
fn skip_buttons_move_five_seconds_and_show_the_file_name() {
    let mut rt = opened((800.0, 450.0));
    // In a window the title bar names the file; in fullscreen the controls do.
    assert!(rt.find("name").is_none());
    rt.set_full_screen(true);
    rt.frame(0.016);
    assert!(rt.find("name").is_some());
    rt.set_full_screen(false);
    rt.frame(0.016);
    let p = rt.state.player.clone().unwrap();
    tap(&mut rt, "play");
    let start = p.time();
    tap(&mut rt, "forward");
    assert!((p.time() - (start + 5.0)).abs() < 0.1, "time {}", p.time());
    tap(&mut rt, "back");
    assert!((p.time() - start).abs() < 0.1, "time {}", p.time());
}

#[test]
fn keyboard_jumps_steps_and_percentages() {
    let mut rt = opened((800.0, 450.0));
    let p = rt.state.player.clone().unwrap();
    press(&mut rt, " ");
    press(&mut rt, "l");
    assert!((p.time() - 10.0).abs() < 0.2, "time {}", p.time());
    key(
        &mut rt,
        Key::Left,
        Mods {
            shift: true,
            ..Mods::default()
        },
    );
    assert!(p.time() < 0.2, "time {}", p.time());
    press(&mut rt, "5");
    let d = p.duration().unwrap();
    assert!((p.time() - d / 2.0).abs() < 0.2, "time {}", p.time());
    key(&mut rt, Key::Home, Mods::default());
    assert!(p.time() < 0.2);
}

#[test]
fn speed_keys_and_menu_change_the_rate() {
    let mut rt = opened((800.0, 450.0));
    let p = rt.state.player.clone().unwrap();
    press(&mut rt, "]");
    assert_eq!(p.rate(), 1.25);
    press(&mut rt, "[");
    press(&mut rt, "[");
    assert_eq!(p.rate(), 0.75);
    press(&mut rt, "\\");
    assert_eq!(p.rate(), 1.0);
    tap(&mut rt, "speed");
    assert_eq!(rt.state.menu, Some(Menu::Speed));
    tap(&mut rt, "rate-2");
    assert_eq!(p.rate(), 2.0);
    assert_eq!(rt.state.menu, None);
    assert_eq!(rate_label(1.25), "1.25×");
    assert_eq!(rate_label(2.0), "2×");
}

#[test]
fn picture_menu_and_key_change_the_fit() {
    let mut rt = opened((800.0, 450.0));
    press(&mut rt, "a");
    assert_eq!(rt.state.fit, Fit::Fill);
    tap(&mut rt, "picture");
    tap(&mut rt, "fit-16:9");
    assert_eq!(rt.state.fit, Fit::Wide);
    let (x, _) = rt.find("video").unwrap();
    assert!((x - 400.0).abs() < 1.0);
}

#[test]
fn dropped_subtitles_show_and_shift() {
    let dir = std::env::temp_dir().join(format!("voidreel-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let srt = dir.join("clip.srt");
    std::fs::write(
        &srt,
        "1\n00:00:00,000 --> 00:00:30,000\nHello <b>there</b>\n",
    )
    .unwrap();
    let mut rt = opened((800.0, 450.0));
    rt.drop_files(vec![srt.clone()], Some((30.0, 50.0)));
    rt.frame(0.1);
    let p = rt.state.player.clone().unwrap();
    assert_eq!(rt.state.subs.len(), 1, "the video keeps playing");
    assert!(p.active_text_track().is_some());
    rt.frame(0.2);
    assert_eq!(p.active_text_cue().as_deref(), Some("Hello there"));
    assert!(rt.find("caption").is_some());
    press(&mut rt, "x");
    assert_eq!(rt.state.sub_delay, 0.1);
    press(&mut rt, "s");
    assert!(p.active_text_track().is_none());
    assert!(rt.find("caption").is_none());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn queue_advances_and_repeat_one_restarts() {
    let mut s = State::default();
    s.open_all(vec![CLIP.into(), CLIP.into()]);
    let mut rt = runtime(s, (800.0, 450.0));
    rt.frame(0.0);
    assert_eq!(rt.state.queue.len(), 2);
    press(&mut rt, "q");
    assert!(rt.find("queue").is_some());
    tap(&mut rt, "queue-1");
    assert_eq!(rt.state.index, 1);
    press(&mut rt, "n");
    assert_eq!(rt.state.index, 0);
    let p = rt.state.player.clone().unwrap();
    let d = p.duration().unwrap();
    p.seek(d - 0.2);
    for _ in 0..10 {
        rt.frame(0.1);
    }
    assert_eq!(
        rt.state.index, 1,
        "the next file plays after the first ends"
    );
    rt.state.repeat = Repeat::One;
    let second = rt.state.player.clone().unwrap();
    second.seek(d - 0.2);
    for _ in 0..10 {
        rt.frame(0.1);
    }
    assert_eq!(rt.state.index, 1);
    assert!(second.is_playing() && second.time() < d - 1.0);
}

#[test]
fn ab_loop_returns_to_the_start_point() {
    let mut rt = opened((800.0, 450.0));
    let p = rt.state.player.clone().unwrap();
    p.seek(2.0);
    rt.frame(0.1);
    press(&mut rt, "b");
    p.seek(4.0);
    rt.frame(0.1);
    press(&mut rt, "b");
    assert_eq!(rt.state.loop_b.map(f64::round), Some(4.0));
    for _ in 0..12 {
        rt.frame(0.1);
    }
    assert!(p.time() < 4.2 && p.time() > 1.9, "time {}", p.time());
    press(&mut rt, "b");
    assert!(rt.state.loop_a.is_none());
}

#[test]
fn info_panel_toggles_and_escape_closes_it_first() {
    let mut rt = opened((800.0, 450.0));
    press(&mut rt, "i");
    assert!(rt.find("info").is_some());
    key(&mut rt, Key::Escape, Mods::default());
    assert!(rt.find("info").is_none());
}

#[test]
fn settings_and_recent_files_persist() {
    let dir = std::env::temp_dir().join(format!("voidreel-prefs-{}", std::process::id()));
    let file = dir.join("prefs.json");
    let mut s = State::default();
    s.load_prefs(Prefs::at(&file));
    s.set_volume(0.4);
    s.cycle_repeat();
    s.set_sub_size(1.3);
    s.open(CLIP.into());
    let mut again = State::default();
    again.load_prefs(Prefs::at(&file));
    assert_eq!(again.volume, 0.4);
    assert_eq!(again.repeat, Repeat::All);
    assert_eq!(again.sub_size, 1.3);
    assert!(again.recent[0].ends_with("test-pattern.mp4"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn fullscreen_controls_clear_the_picture_until_pointer_moves() {
    let mut s = State::default();
    s.open(CLIP.into());
    let mut rt = runtime(s, (800.0, 450.0));
    rt.set_full_screen(true);
    rt.frame(0.0);
    assert!(rt.find("controls").is_some());
    for _ in 0..30 {
        rt.frame(0.1);
    }
    assert!(rt.find("controls").is_none());
    rt.pointer_move(250.0, 100.0);
    rt.frame(0.01);
    assert!(rt.find("controls").is_some());
}

#[test]
fn controls_work_after_open_and_playback_can_be_replaced() {
    let mut rt = runtime(State::default(), (380.0, 300.0));
    rt.frame(0.0);
    assert!(rt.wake_deadline().is_none());
    rt.drop_files(vec![CLIP.into()], Some((30.0, 50.0)));
    rt.frame(0.016);
    let first = rt.state.player.clone().unwrap();
    assert!(first.is_playing() && !first.muted(), "{:?}", first.state());
    for key in ["play", "volume", "mute", "open", "fullscreen"] {
        let (x, y) = rt.find(key).unwrap();
        assert!(x > 0.0 && x < 380.0 && y > 0.0 && y < 300.0, "{key}");
    }
    tap(&mut rt, "mute");
    assert!(first.muted());
    press(&mut rt, " ");
    assert!(!first.is_playing());
    press(&mut rt, " ");
    assert!(first.is_playing());
    rt.drop_files(vec![CLIP.into()], Some((30.0, 50.0)));
    rt.frame(0.016);
    assert!(!first.is_playing());
    assert!(rt.state.player.as_ref().unwrap().muted());
}

#[test]
fn dropping_a_missing_file_shows_a_recovery_button() {
    let mut rt = runtime(State::default(), (380.0, 300.0));
    rt.frame(0.0);
    rt.drop_files(vec!["missing-test-file.mp4".into()], Some((20.0, 20.0)));
    rt.frame(0.016);
    assert!(rt.state.error().is_some());
    assert!(rt.find("open").is_some());
}

#[test]
fn open_button_and_cancel_work_at_both_sizes() {
    for size in [(380.0, 300.0), (960.0, 620.0)] {
        let mut rt = runtime(State::default(), size);
        rt.frame(0.0);
        let (x, y) = rt.find("open").expect("open button");
        assert!(x > 0.0 && x < size.0 && y > 0.0 && y < size.1);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert_eq!(rt.file_dialog().unwrap().1.title, "Open video");
        rt.resolve_file_dialog_files(None).unwrap();
        rt.frame(0.032);
        assert!(rt.state.player.is_none() && rt.state.error().is_none());
    }
}

#[test]
fn recent_files_reopen_from_the_welcome_screen() {
    let s = State {
        recent: vec![
            std::fs::canonicalize(CLIP)
                .unwrap()
                .to_string_lossy()
                .into_owned(),
        ],
        ..State::default()
    };
    let mut rt = runtime(s, (960.0, 620.0));
    rt.frame(0.0);
    tap(&mut rt, "recent-0");
    assert!(rt.state.player.is_some());
}

/// A runtime whose library watches `src`, scanned to the end.
fn library_runtime() -> Runtime<State> {
    let mut s = State::default();
    s.library.folders = vec![PathBuf::from("tests/fixtures")];
    s.library.rescan(None);
    let mut rt = runtime(s, (960.0, 620.0));
    for _ in 0..400 {
        rt.frame(0.016);
        if !rt.state.library.scanning {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    rt.frame(0.016);
    assert!(!rt.state.library.scanning, "the scan finishes");
    rt
}

#[test]
fn library_is_the_start_screen_and_plays_a_tile() {
    let mut rt = library_runtime();
    assert!(rt.find("library").is_some());
    assert!(rt.find("welcome").is_none());
    assert_eq!(rt.state.library.entries.len(), 1);
    assert!(rt.state.library.entries[0].poster.is_some());
    tap(&mut rt, "lib-0");
    assert!(rt.state.player.is_some());
    assert_eq!(rt.state.queue.len(), 1);
    assert!(rt.find("library").is_none(), "playing leaves the library");
    key(&mut rt, Key::Command('l'), Mods::default());
    assert!(rt.find("library").is_some());
    assert!(
        !rt.state.player.as_ref().unwrap().is_playing(),
        "the video waits"
    );
    key(&mut rt, Key::Escape, Mods::default());
    assert!(rt.find("library").is_none());
}

#[test]
fn library_search_and_sort_filter_the_grid() {
    let mut rt = library_runtime();
    rt.state.search = TextEdit::new("nothing like this");
    rt.frame(0.016);
    assert!(rt.state.library.shown.is_empty());
    assert!(rt.find("library-empty").is_some());
    key(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.search.text.is_empty());
    rt.frame(0.016);
    assert!(rt.find("lib-0").is_some());
    tap(&mut rt, "sort-name");
    assert_eq!(rt.state.library.sort, library::Sort::Name);
}

#[test]
fn folders_are_added_from_the_picker_and_removed() {
    let mut rt = runtime(State::default(), (960.0, 620.0));
    rt.frame(0.0);
    assert!(
        rt.find("library").is_none(),
        "no folders: the welcome screen"
    );
    tap(&mut rt, "welcome-library");
    assert_eq!(
        rt.file_dialog().unwrap().1.title,
        "Add a folder to the library"
    );
    rt.resolve_file_dialog(Some(PathBuf::from("tests/fixtures")))
        .unwrap();
    rt.frame(0.016);
    assert_eq!(
        rt.state.library.folders,
        vec![PathBuf::from("tests/fixtures")]
    );
    assert!(rt.find("library").is_some());
    tap(&mut rt, "library-folders");
    tap(&mut rt, "folder-remove-0");
    assert!(rt.state.library.folders.is_empty());
}

#[test]
fn launch_is_idle_until_a_file_is_opened() {
    let state = State::default();
    assert!(state.player.is_none());
    assert!(state.error().is_none());
    assert!(state.volume > 0.0 && !state.muted);
}

#[test]
fn missing_video_leaves_the_player_ready_to_open_another() {
    let mut state = State::default();
    state.open("missing-test-file.mp4".into());
    assert!(state.error().is_some());
    assert!(state.player.is_none());
}

#[test]
fn mute_restores_previous_level_and_recovers_from_zero() {
    let mut state = State::default();
    state.set_volume(0.35);
    state.mute();
    assert!(state.muted);
    state.mute();
    assert_eq!(state.volume, 0.35);
    state.set_volume(0.0);
    state.mute();
    assert!(state.volume > 0.0 && !state.muted);
}

#[test]
fn settings_open_from_the_title_bar_and_pick_a_theme() {
    let mut rt = runtime(State::default(), (1100.0, 720.0));
    rt.frame(0.0);
    assert!(
        rt.find("titlebar").is_some(),
        "the app draws its own title bar"
    );
    tap(&mut rt, "titlebar-settings");
    assert!(rt.state.settings_open);
    tap(&mut rt, "theme-aura");
    assert_eq!(rt.state.theme_id, "aura");
    tap(&mut rt, "mode-light");
    assert_eq!(rt.state.mode, crate::theme::Mode::Light);
    assert_eq!(crate::theme::get(), crate::theme::find("aura").light);
    key(&mut rt, Key::Escape, Mods::default());
    assert!(!rt.state.settings_open);
}

#[test]
fn playback_settings_change_behaviour() {
    let mut rt = runtime(State::default(), (1100.0, 720.0));
    rt.frame(0.0);
    key(&mut rt, Key::Command(','), Mods::default());
    assert!(rt.state.settings_open);
    tap(&mut rt, "settings-tab-playback");
    tap(&mut rt, "skip-15");
    assert_eq!(rt.state.skip_secs, 15.0);
    assert!(rt.state.autoplay);
    tap(&mut rt, "autoplay");
    assert!(!rt.state.autoplay);
    tap(&mut rt, "settings-tab-about");
    assert!(rt.find("about-logo").is_some());
}

#[test]
#[ignore = "needs a local web server on 127.0.0.1:8765 serving test-pattern.mp4"]
fn plays_a_direct_link() {
    let mut rt = runtime(State::default(), (960.0, 620.0));
    rt.frame(0.0);
    rt.state.open_link("http://127.0.0.1:8765/test-pattern.mp4");
    for _ in 0..300 {
        rt.frame(0.016);
        if rt
            .state
            .player
            .as_ref()
            .is_some_and(|p| p.duration().is_some())
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let p = rt.state.player.as_ref().expect("a player");
    assert!(
        p.duration().is_some_and(|d| (d - 12.0).abs() < 0.5),
        "{:?} {:?}",
        p.state(),
        p.duration()
    );
    assert_eq!(rt.state.name.as_deref(), Some("test-pattern.mp4"));
    assert!(rt.state.recent[0].starts_with("http://"));
}

#[test]
fn continue_watching_lists_recent_videos_with_a_resume_point() {
    let mut s = State {
        recent: vec!["C:\\a.mp4".into(), "C:\\b.mp4".into(), "C:\\c.mp4".into()],
        ..Default::default()
    };
    s.resume.insert("C:\\a.mp4|100".into(), 42.0);
    s.resume.insert("C:\\c.mp4|7".into(), 9.0);
    let list = s.continue_watching();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].path, PathBuf::from("C:\\a.mp4"));
    assert_eq!(list[0].at, 42.0);
    assert_eq!(list[1].path, PathBuf::from("C:\\c.mp4"));
}

#[test]
fn the_link_dialog_opens_with_ctrl_u_and_closes_with_escape() {
    let mut rt = runtime(State::default(), (960.0, 620.0));
    rt.frame(0.0);
    key(&mut rt, Key::Command('u'), Mods::default());
    assert!(rt.state.link_open);
    assert!(rt.find("link-input").is_some());
    key(&mut rt, Key::Escape, Mods::default());
    assert!(!rt.state.link_open);
    assert!(rt.find("link-input").is_none());
}

#[test]
fn the_mini_player_shrinks_the_window_and_escape_brings_it_back() {
    let mut rt = opened((960.0, 620.0));
    key(&mut rt, Key::Command('m'), Mods::default());
    assert_eq!(rt.state.mini, Some((960.0, 620.0)));
    key(&mut rt, Key::Escape, Mods::default());
    assert_eq!(rt.state.mini, None);
}

#[test]
fn a_link_downloads_with_progress_and_then_plays() {
    let fake = std::env::current_dir()
        .unwrap()
        .join("tests/fixtures/fake-yt-dlp.bat");
    // SAFETY: no other test reads or writes this variable.
    #[allow(unsafe_code)]
    unsafe {
        std::env::set_var("VOIDREEL_YTDLP", &fake)
    };
    let dir = std::env::temp_dir().join("voidreel-download-test");
    let mut rt = runtime(
        State {
            download_dir: Some(dir.clone()),
            ..Default::default()
        },
        (960.0, 620.0),
    );
    rt.frame(0.0);
    rt.state
        .download_link("https://www.youtube.com/watch?v=abc");
    assert_eq!(rt.state.downloads.len(), 1);
    for _ in 0..200 {
        rt.frame(0.016);
        if rt.state.downloads[0].state != download::State::Running {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let d = &rt.state.downloads[0];
    assert_eq!(d.title, "Test pattern");
    let download::State::Done(path) = &d.state else {
        panic!("{:?}", d.state)
    };
    assert!(path.ends_with("test-pattern.mp4"));
    assert!(rt.find("downloads").is_some());
    let id = d.id;
    rt.state.play_download(id);
    rt.frame(0.016);
    assert!(rt.state.downloads.is_empty());
    assert!(rt.state.player.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "downloads yt-dlp and a YouTube video from the internet"]
fn a_real_youtube_link_downloads_and_plays() {
    if !download::have_ytdlp() {
        download::fetch_ytdlp().expect("fetch yt-dlp");
    }
    assert!(download::have_ytdlp());
    let dir = std::env::temp_dir().join("voidreel-real-download");
    let _ = std::fs::remove_dir_all(&dir);
    let mut rt = runtime(
        State {
            download_dir: Some(dir.clone()),
            ..Default::default()
        },
        (960.0, 620.0),
    );
    rt.frame(0.0);
    // "Me at the zoo", 19 seconds.
    rt.state
        .download_link("https://www.youtube.com/watch?v=jNQXAC9IVRw");
    let mut seen_progress = false;
    for _ in 0..6000 {
        rt.frame(0.016);
        let d = &rt.state.downloads[0];
        seen_progress |= d.percent > 0.0;
        if d.state != download::State::Running {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let d = &rt.state.downloads[0];
    println!(
        "title: {} | detail: {} | state: {:?}",
        d.title, d.detail, d.state
    );
    let download::State::Done(path) = d.state.clone() else {
        panic!("{:?}", d.state)
    };
    assert!(path.is_file(), "{path:?}");
    assert!(seen_progress);
    let id = d.id;
    rt.state.play_download(id);
    for _ in 0..300 {
        rt.frame(0.016);
        if rt
            .state
            .player
            .as_ref()
            .is_some_and(|p| p.duration().is_some())
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let p = rt.state.player.as_ref().expect("a player");
    println!(
        "file: {} | duration: {:?} | error: {:?}",
        path.display(),
        p.duration(),
        rt.state.error()
    );
    assert!(p.duration().is_some_and(|d| (d - 19.0).abs() < 2.0));
}

#[test]
fn windowed_controls_fade_away_while_playing_and_leave_a_hairline() {
    let mut rt = opened((800.0, 450.0));
    let p = rt.state.player.clone().unwrap();
    if !p.is_playing() {
        tap(&mut rt, "play");
    }
    assert!(p.is_playing());
    assert!(rt.find("controls").is_some());
    // Over the controls they stay; over the picture they leave once the pointer rests.
    rt.pointer_move(400.0, 150.0);
    for _ in 0..30 {
        rt.frame(0.1);
    }
    assert!(
        rt.find("controls").is_none(),
        "controls should hide while playing"
    );
    assert!(rt.find("progress-line").is_some());
    rt.pointer_move(420.0, 160.0);
    rt.frame(0.01);
    assert!(rt.find("controls").is_some());
    assert!(rt.find("progress-line").is_none());
    // Paused, they stay.
    tap(&mut rt, "play");
    for _ in 0..30 {
        rt.frame(0.1);
    }
    assert!(rt.find("controls").is_some());
}

#[test]
fn home_button_and_ctrl_h_go_back_to_the_start_page() {
    let mut rt = opened((800.0, 450.0));
    assert!(rt.state.player.is_some());
    tap(&mut rt, "titlebar-home");
    assert!(rt.state.player.is_none());
    assert!(rt.state.queue.is_empty());
    assert!(rt.find("welcome").is_some());
    rt.state.open(CLIP.into());
    rt.frame(0.016);
    assert!(rt.state.player.is_some());
    key(&mut rt, Key::Command('h'), Mods::default());
    assert!(rt.state.player.is_none());
    rt.state.open(CLIP.into());
    rt.frame(0.016);
    tap(&mut rt, "titlebar-brand");
    assert!(rt.state.player.is_none());
}
