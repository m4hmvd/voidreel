use rune::Icon;

// One family: a 24 pt grid, 1.75 pt round strokes, and solid shapes only where a glyph is the
// action itself (play, pause). Drawn at 16–18 pt in the transport.
macro_rules! glyph {
    ($name:ident, $content:literal) => {
        pub(super) static $name: Icon = Icon::svg(
            concat!("voidreel-2-", stringify!($name)),
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#,
                $content,
                "</svg>"
            ),
        );
    };
}

glyph!(
    FOLDER,
    r#"<path d="M3.75 8.25V6.5a1.75 1.75 0 0 1 1.75-1.75h3.6c.5 0 .97.21 1.3.58l1.35 1.5c.33.37.8.58 1.3.58h5.45a1.75 1.75 0 0 1 1.75 1.75v.09"/><path d="M3.9 10.6a1.75 1.75 0 0 1 1.72-1.43h13.9a1.4 1.4 0 0 1 1.37 1.7l-1.5 7a1.75 1.75 0 0 1-1.71 1.38H5.5a1.75 1.75 0 0 1-1.75-1.75Z"/>"#
);
glyph!(
    PLAY,
    r#"<path fill="currentColor" stroke="none" d="M7.5 5.3c0-1.17 1.27-1.89 2.27-1.29l10.2 6.2a1.94 1.94 0 0 1 0 3.31l-10.2 6.2c-1 .61-2.27-.11-2.27-1.28Z"/>"#
);
glyph!(
    PAUSE,
    r#"<rect x="6" y="4.75" width="4" height="14.5" rx="1.4" fill="currentColor" stroke="none"/><rect x="14" y="4.75" width="4" height="14.5" rx="1.4" fill="currentColor" stroke="none"/>"#
);
glyph!(
    REPLAY,
    r#"<path d="M4.25 12a7.75 7.75 0 1 0 2.27-5.48L4.25 8.75"/><path d="M4.25 4.5v4.25H8.5"/>"#
);
glyph!(
    BACK,
    r#"<path d="M4.75 12a7.25 7.25 0 1 0 2.12-5.13L4.75 9"/><path d="M4.75 4.75V9H9"/><path fill="currentColor" stroke="none" d="M13.9 9.2c0-.5-.56-.79-.97-.5l-3.2 2.3a.62.62 0 0 0 0 1l3.2 2.3c.41.3.97 0 .97-.5Z"/>"#
);
glyph!(
    FORWARD,
    r#"<path d="M19.25 12a7.25 7.25 0 1 1-2.12-5.13L19.25 9"/><path d="M19.25 4.75V9H15"/><path fill="currentColor" stroke="none" d="M10.1 9.2c0-.5.56-.79.97-.5l3.2 2.3c.34.25.34.75 0 1l-3.2 2.3c-.41.3-.97 0-.97-.5Z"/>"#
);
glyph!(
    VOLUME_HIGH,
    r#"<path d="M3.75 10.1v3.8c0 .62.5 1.1 1.1 1.1h2.3l3.86 3.3c.7.6 1.74.1 1.74-.8V6.5c0-.9-1.05-1.4-1.74-.8L7.15 9H4.85c-.6 0-1.1.5-1.1 1.1Z"/><path d="M15.6 9.2a4 4 0 0 1 0 5.6"/><path d="M18.3 6.6a7.7 7.7 0 0 1 0 10.8"/>"#
);
glyph!(
    VOLUME_LOW,
    r#"<path d="M3.75 10.1v3.8c0 .62.5 1.1 1.1 1.1h2.3l3.86 3.3c.7.6 1.74.1 1.74-.8V6.5c0-.9-1.05-1.4-1.74-.8L7.15 9H4.85c-.6 0-1.1.5-1.1 1.1Z"/><path d="M15.6 9.2a4 4 0 0 1 0 5.6"/>"#
);
glyph!(
    MUTED,
    r#"<path d="M3.75 10.1v3.8c0 .62.5 1.1 1.1 1.1h2.3l3.86 3.3c.7.6 1.74.1 1.74-.8V6.5c0-.9-1.05-1.4-1.74-.8L7.15 9H4.85c-.6 0-1.1.5-1.1 1.1Z"/><path d="m16 9.75 4.5 4.5m0-4.5-4.5 4.5"/>"#
);
glyph!(
    EXPAND,
    r#"<path d="M4.75 9V6.5a1.75 1.75 0 0 1 1.75-1.75H9"/><path d="M15 4.75h2.5a1.75 1.75 0 0 1 1.75 1.75V9"/><path d="M19.25 15v2.5a1.75 1.75 0 0 1-1.75 1.75H15"/><path d="M9 19.25H6.5a1.75 1.75 0 0 1-1.75-1.75V15"/>"#
);
glyph!(
    SUBTITLES,
    r#"<rect x="3.75" y="5.75" width="16.5" height="12.5" rx="2.25"/><path d="M10.4 10.6a2 2 0 1 0 0 2.8"/><path d="M16.4 10.6a2 2 0 1 0 0 2.8"/>"#
);
glyph!(
    PICTURE,
    r#"<rect x="3.75" y="5.75" width="16.5" height="12.5" rx="2.25"/><path d="M7.5 9.25v-.5h2.5"/><path d="M16.5 14.75v.5H14"/>"#
);
glyph!(
    QUEUE,
    r#"<path d="M4.75 6.75h10.5"/><path d="M4.75 12h10.5"/><path d="M4.75 17.25h6.5"/><path fill="currentColor" stroke="none" d="M15.5 14.9c0-.55.6-.9 1.08-.62l3.4 2.1c.45.28.45.93 0 1.2l-3.4 2.1c-.48.3-1.08-.06-1.08-.62Z"/>"#
);
glyph!(
    NEXT,
    r#"<path fill="currentColor" stroke="none" d="M5.5 6.6c0-.95 1.04-1.53 1.85-1.04l8.1 5.06a1.62 1.62 0 0 1 0 2.76l-8.1 5.06c-.81.5-1.85-.09-1.85-1.04Z"/><path d="M18.5 5.5v13"/>"#
);
glyph!(
    PREVIOUS,
    r#"<path fill="currentColor" stroke="none" d="M18.5 6.6c0-.95-1.04-1.53-1.85-1.04l-8.1 5.06a1.62 1.62 0 0 0 0 2.76l8.1 5.06c.81.5 1.85-.09 1.85-1.04Z"/><path d="M5.5 5.5v13"/>"#
);
glyph!(
    SHUFFLE,
    r#"<path d="M3.75 7.25h2.6c1.3 0 2.5.66 3.2 1.76l3.9 5.98a3.8 3.8 0 0 0 3.2 1.76h3.1"/><path d="M3.75 16.75h2.6c1.3 0 2.5-.66 3.2-1.76l.45-.7"/><path d="M13.2 9.7l.25-.4a3.8 3.8 0 0 1 3.2-1.75h3.1"/><path d="m17.75 4.75 2.5 2.5-2.5 2.5"/><path d="m17.75 14.25 2.5 2.5-2.5 2.5"/>"#
);
glyph!(
    REPEAT,
    r#"<path d="M4.75 11.25V10a3.25 3.25 0 0 1 3.25-3.25h11.25"/><path d="m16.75 4.25 2.5 2.5-2.5 2.5"/><path d="M19.25 12.75V14A3.25 3.25 0 0 1 16 17.25H4.75"/><path d="m7.25 19.75-2.5-2.5 2.5-2.5"/>"#
);
glyph!(
    REPEAT_ONE,
    r#"<path d="M4.75 11.25V10a3.25 3.25 0 0 1 3.25-3.25h11.25"/><path d="m16.75 4.25 2.5 2.5-2.5 2.5"/><path d="M19.25 12.75V14A3.25 3.25 0 0 1 16 17.25H4.75"/><path d="m7.25 19.75-2.5-2.5 2.5-2.5"/><path d="M11.25 10.75 12.5 10v4.25"/>"#
);
glyph!(
    SEARCH,
    r#"<circle cx="10.75" cy="10.75" r="6"/><path d="m15.25 15.25 4 4"/>"#
);
glyph!(
    LIBRARY,
    r#"<rect x="3.75" y="4.75" width="7" height="6.5" rx="1.5"/><rect x="13.25" y="4.75" width="7" height="6.5" rx="1.5"/><rect x="3.75" y="13.75" width="7" height="6.5" rx="1.5"/><rect x="13.25" y="13.75" width="7" height="6.5" rx="1.5"/>"#
);
// Settings and home are Lucide's `settings` and `house` (ISC licence, lucide.dev).
glyph!(
    GEAR,
    r#"<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915"/><circle cx="12" cy="12" r="3"/>"#
);
glyph!(
    HOME,
    r#"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#
);
glyph!(
    PALETTE,
    r#"<path d="M12 4.25a7.75 7.75 0 0 0 0 15.5c1.1 0 1.75-.75 1.75-1.6 0-.45-.2-.8-.45-1.1-.25-.3-.45-.65-.45-1.1 0-.9.75-1.6 1.65-1.6h1.9a3.75 3.75 0 0 0 3.35-3.7c0-3.45-3.5-6.4-7.75-6.4Z"/><circle cx="8" cy="11.25" r="1" fill="currentColor" stroke="none"/><circle cx="10.25" cy="7.9" r="1" fill="currentColor" stroke="none"/><circle cx="14.25" cy="7.9" r="1" fill="currentColor" stroke="none"/>"#
);
glyph!(
    KEYBOARD,
    r#"<rect x="3.25" y="6.25" width="17.5" height="11.5" rx="2.25"/><path d="M7 10h.01M10 10h.01M13 10h.01M16.5 10h.01M8.5 14h7"/>"#
);
glyph!(
    INFO,
    r#"<circle cx="12" cy="12" r="7.75"/><path d="M12 11v4.75"/><path d="M12 8.25h.01"/>"#
);
glyph!(
    MINI_PLAYER,
    r#"<rect x="3.75" y="5.25" width="16.5" height="13.5" rx="2.25"/><rect x="11.75" y="11.75" width="6" height="4.5" rx="1" fill="currentColor" stroke="none"/>"#
);
glyph!(
    PIN,
    r#"<path d="M9.25 4.75h5.5M10.25 4.75v5l-2.5 3.25h8.5l-2.5-3.25v-5M12 13v6.25"/>"#
);
glyph!(
    DOWNLOAD,
    r#"<path d="M12 4.75v10.5M7.75 11l4.25 4.25L16.25 11M5.75 19.25h12.5"/>"#
);
glyph!(
    LINK,
    r#"<path d="M10.5 13.5a3.25 3.25 0 0 0 4.6 0l3.15-3.15a3.25 3.25 0 0 0-4.6-4.6l-1.1 1.1"/><path d="M13.5 10.5a3.25 3.25 0 0 0-4.6 0l-3.15 3.15a3.25 3.25 0 0 0 4.6 4.6l1.1-1.1"/>"#
);
glyph!(
    ARROW_LEFT,
    r#"<path d="M18.25 12H5.75M11 6.75 5.75 12 11 17.25"/>"#
);
glyph!(
    SLIDERS,
    r#"<path d="M4.75 7.25h8.5M17.25 7.25h2M4.75 16.75h2M10.75 16.75h8.5"/><circle cx="15.25" cy="7.25" r="2"/><circle cx="8.75" cy="16.75" r="2"/>"#
);
glyph!(PLUS, r#"<path d="M12 5.75v12.5M5.75 12h12.5"/>"#);
glyph!(
    CLOSE,
    r#"<path d="m6.75 6.75 10.5 10.5m0-10.5-10.5 10.5"/>"#
);
glyph!(CHECK, r#"<path d="m5.75 12.5 4 4 8.5-9"/>"#);
glyph!(
    COLLAPSE,
    r#"<path d="M9 4.75V7.5A1.5 1.5 0 0 1 7.5 9H4.75"/><path d="M19.25 9H16.5A1.5 1.5 0 0 1 15 7.5V4.75"/><path d="M15 19.25V16.5a1.5 1.5 0 0 1 1.5-1.5h2.75"/><path d="M4.75 15H7.5A1.5 1.5 0 0 1 9 16.5v2.75"/>"#
);
glyph!(
    BOOKMARK,
    r#"<path d="M18.25 20.25 12 16.75l-6.25 3.5V5.5A1.75 1.75 0 0 1 7.5 3.75h9a1.75 1.75 0 0 1 1.75 1.75Z"/>"#
);
glyph!(
    ROTATE_RIGHT,
    r#"<path d="M20.25 12a8.25 8.25 0 1 1-8.25-8.25c2.3 0 4.5.92 6.18 2.51l2.07 2.07"/><path d="M20.25 3.75v4.6h-4.6"/>"#
);
glyph!(
    ROTATE_LEFT,
    r#"<path d="M3.75 12A8.25 8.25 0 1 0 12 3.75c-2.3 0-4.5.92-6.18 2.51L3.75 8.33"/><path d="M3.75 3.75v4.6h4.6"/>"#
);
glyph!(
    MIRROR,
    r#"<path d="M12 3.5v2"/><path d="M12 9v2"/><path d="M12 13v2"/><path d="M12 18.5v2"/><path d="m8.25 7.5-4.5 4.5 4.5 4.5Z"/><path d="m15.75 7.5 4.5 4.5-4.5 4.5Z"/>"#
);
glyph!(
    GRIP,
    r#"<circle cx="9" cy="6" r="1" fill="currentColor"/><circle cx="15" cy="6" r="1" fill="currentColor"/><circle cx="9" cy="12" r="1" fill="currentColor"/><circle cx="15" cy="12" r="1" fill="currentColor"/><circle cx="9" cy="18" r="1" fill="currentColor"/><circle cx="15" cy="18" r="1" fill="currentColor"/>"#
);
glyph!(
    SAVE,
    r#"<path d="M15.1 3.75c.47 0 .91.18 1.24.51l3.4 3.4c.33.33.51.77.51 1.24v9.35a1.75 1.75 0 0 1-1.75 1.75H5.5a1.75 1.75 0 0 1-1.75-1.75V5.5A1.75 1.75 0 0 1 5.5 3.75Z"/><path d="M16.75 20.25v-6.5a1 1 0 0 0-1-1h-7.5a1 1 0 0 0-1 1v6.5"/><path d="M7.25 3.75V7.5a1 1 0 0 0 1 1h6"/>"#
);
