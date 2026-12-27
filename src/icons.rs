//! The app's icons: SVG bodies on a 16-point grid, stroked in `currentColor`.

use rune::Icon;

macro_rules! icon {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon { name: $id, view: 16.0, body: $body };
    };
}

icon!(
    LIBRARY,
    "wam-library",
    r#"<rect x="2.5" y="3" width="3" height="10" rx="0.7" stroke="currentColor" stroke-width="1.2" fill="none"/><rect x="6.5" y="3" width="3" height="10" rx="0.7" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M11 4.2L13.6 3.6L14.7 12.2L12.1 12.8Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    DOWNLOAD,
    "wam-download",
    r#"<path d="M8 2.5V10M4.8 7.2L8 10.4L11.2 7.2M3 13H13" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    LINK,
    "wam-link",
    r#"<path d="M6.8 9.2a2.2 2.2 0 0 0 3.1 0l2.2-2.2a2.2 2.2 0 0 0-3.1-3.1l-.6.6M9.2 6.8a2.2 2.2 0 0 0-3.1 0L3.9 9a2.2 2.2 0 0 0 3.1 3.1l.6-.6" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    UNLINK,
    "wam-unlink",
    r#"<path d="M6.8 9.2a2.2 2.2 0 0 0 3.1 0l2.2-2.2a2.2 2.2 0 0 0-3.1-3.1l-.6.6M9.2 6.8a2.2 2.2 0 0 0-3.1 0L3.9 9a2.2 2.2 0 0 0 3.1 3.1l.6-.6M2.5 2.5L13.5 13.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SLIDERS,
    "wam-sliders",
    r#"<path d="M3 5H13M3 11H13" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/><circle cx="6" cy="5" r="1.6" fill="currentColor"/><circle cx="10.5" cy="11" r="1.6" fill="currentColor"/>"#
);
icon!(
    REFRESH,
    "wam-refresh",
    r#"<path d="M13 8A5 5 0 1 1 11.5 4.5M13 2.8V5.6H10.2" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    TRASH,
    "wam-trash",
    r#"<path d="M3 4.5H13M6.5 4.5V3H9.5V4.5M4.5 4.5L5 13H11L11.5 4.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    MORE,
    "wam-more",
    r#"<circle cx="3.5" cy="8" r="1.2" fill="currentColor"/><circle cx="8" cy="8" r="1.2" fill="currentColor"/><circle cx="12.5" cy="8" r="1.2" fill="currentColor"/>"#
);
icon!(
    CHECK_CIRCLE,
    "wam-check-circle",
    r#"<circle cx="8" cy="8" r="5.6" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M5.7 8.1L7.3 9.7L10.4 6.4" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    ALERT,
    "wam-alert",
    r#"<path d="M8 2.6L14 13H2Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/><path d="M8 6.6V9.6" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/><circle cx="8" cy="11.3" r="0.7" fill="currentColor"/>"#
);
icon!(
    SWORDS,
    "wam-swords",
    r#"<path d="M3 2.8L12 11.8M13 2.8L4 11.8M9.6 9.4L12.8 12.6M6.4 9.4L3.2 12.6M10.6 13.4L12.6 11.4M5.4 13.4L3.4 11.4" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" fill="none"/>"#
);
icon!(
    BRANCH,
    "wam-branch",
    r#"<circle cx="5" cy="4" r="1.6" stroke="currentColor" stroke-width="1.2" fill="none"/><circle cx="5" cy="12" r="1.6" stroke="currentColor" stroke-width="1.2" fill="none"/><circle cx="11" cy="6.5" r="1.6" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M5 5.6V10.4M11 8.1C11 10 8.4 10 5.7 10.9" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#
);
icon!(
    EXTERNAL,
    "wam-external",
    r#"<path d="M9 3H13V7M13 3L7.5 8.5M11 9.5V12.5H3.5V5H6.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
);
icon!(
    SEARCH,
    "wam-search",
    r#"<circle cx="7" cy="7" r="3.75" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M10 10L12.75 12.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#
);
