//! Embedded SVG icons used by Solene's UI.
//!
//! The toolbar and page icons come from Lucide 1.96.0 (ISC, with Feather-derived
//! glyphs under MIT); see `assets/icons/LICENSE` and `assets/icons/PROVENANCE.md`.
//! The Solene split-sun logo comes from the repository's `solene-logos/` artwork.

use rune::Icon;

macro_rules! lucide {
    ($name:ident, $file:literal) => {
        pub static $name: Icon = Icon::svg(
            stringify!($name),
            include_str!(concat!("../assets/icons/", $file, ".svg")),
        );
    };
}

lucide!(PANEL_LEFT, "panel-left");
lucide!(ARROW_LEFT, "arrow-left");
lucide!(ARROW_RIGHT, "arrow-right");
lucide!(ROTATE_CW, "rotate-cw");
lucide!(LOCK, "lock");
lucide!(GLOBE, "globe");
lucide!(STAR, "star");
lucide!(PUZZLE, "puzzle");
lucide!(USER, "circle-user");
lucide!(ELLIPSIS, "ellipsis");
lucide!(MINUS, "minus");
lucide!(SQUARE, "square");
lucide!(COPY, "copy");
lucide!(X, "x");
lucide!(PLUS, "plus");
lucide!(PIN, "pin");
lucide!(PIN_OFF, "pin-off");
lucide!(SETTINGS, "settings");
lucide!(SHIELD, "shield");
lucide!(TRIANGLE_ALERT, "triangle-exclamation-point");
lucide!(SERVER_CRASH, "server-crash");
lucide!(REFRESH_CW, "refresh-cw");
lucide!(SEARCH, "search");
lucide!(CLOCK, "clock");
lucide!(INFO, "info");
lucide!(ACTIVITY, "activity");
lucide!(APP_WINDOW, "app-window");
lucide!(ARCHIVE, "archive");
lucide!(ARROW_DOWN, "arrow-down");
lucide!(ARROW_LEFT_RIGHT, "arrow-left-right");
lucide!(ARROW_UP, "arrow-up");
lucide!(BELL, "bell");
lucide!(BOOK_OPEN, "book-open");
lucide!(BOOKMARK, "bookmark");
lucide!(CALCULATOR, "calculator");
lucide!(CAMERA, "camera");
lucide!(CHECK, "check");
lucide!(CHEVRON_DOWN, "chevron-down");
lucide!(CHEVRON_LEFT, "chevron-left");
lucide!(CHEVRON_RIGHT, "chevron-right");
lucide!(CHEVRON_UP, "chevron-up");
lucide!(CIRCLE_ALERT, "circle-alert");
lucide!(CIRCLE_CHECK, "circle-check");
lucide!(COLUMNS_2, "columns-2");
lucide!(COMMAND, "command");
lucide!(CONTRAST, "contrast");
lucide!(COOKIE, "cookie");
lucide!(CORNER_DOWN_LEFT, "corner-down-left");
lucide!(DATABASE, "database");
lucide!(DOWNLOAD, "download");
lucide!(ELLIPSIS_VERTICAL, "ellipsis-vertical");
lucide!(EXTERNAL_LINK, "external-link");
lucide!(EYE_OFF, "eye-off");
lucide!(EYE, "eye");
lucide!(FILE_CODE_2, "file-code-2");
lucide!(FILE_TEXT, "file-text");
lucide!(FILE, "file");
lucide!(FOLDER_OPEN, "folder-open");
lucide!(FOLDER_PLUS, "folder-plus");
lucide!(FOLDER, "folder");
lucide!(GRIP_VERTICAL, "grip-vertical");
lucide!(HARD_DRIVE, "hard-drive");
lucide!(HISTORY, "history");
lucide!(HOUSE, "house");
lucide!(IMAGE, "image");
lucide!(KEY_ROUND, "key-round");
lucide!(KEYBOARD, "keyboard");
lucide!(LAYERS, "layers");
lucide!(LINK, "link");
lucide!(LOCK_OPEN, "lock-open");
lucide!(LOG_IN, "log-in");
lucide!(MAP_PIN, "map-pin");
lucide!(MAXIMIZE, "maximize");
lucide!(MIC, "mic");
lucide!(MINIMIZE, "minimize");
lucide!(MONITOR, "monitor");
lucide!(MOON, "moon");
lucide!(MUSIC, "music");
lucide!(PACKAGE, "package");
lucide!(PALETTE, "palette");
lucide!(PANEL_TOP, "panel-top");
lucide!(PAUSE, "pause");
lucide!(PENCIL, "pencil");
lucide!(PICTURE_IN_PICTURE_2, "picture-in-picture-2");
lucide!(PLAY, "play");
lucide!(POWER, "power");
lucide!(PRINTER, "printer");
lucide!(RESTORE, "restore");
lucide!(ROTATE_CCW, "rotate-ccw");
lucide!(SCAN, "scan");
lucide!(SHARE, "share");
lucide!(SHIELD_ALERT, "shield-alert");
lucide!(SHIELD_CHECK, "shield-check");
lucide!(SHIELD_OFF, "shield-off");
lucide!(SLIDERS_HORIZONTAL, "sliders-horizontal");
lucide!(SUN, "sun");
lucide!(SUNRISE, "sunrise");
lucide!(SUNSET, "sunset");
lucide!(TERMINAL, "terminal");
lucide!(TEXT_SEARCH, "text-search");
lucide!(TRASH_2, "trash-2");
lucide!(TYPE, "type");
lucide!(UNDO_2, "undo-2");
lucide!(UPLOAD, "upload");
lucide!(PERSON, "user");
lucide!(VENETIAN_MASK, "venetian-mask");
lucide!(VIDEO, "video");
lucide!(VOLUME_2, "volume-2");
lucide!(VOLUME_X, "volume-x");
lucide!(WIFI, "wifi");
lucide!(ZAP, "zap");
lucide!(ZOOM_IN, "zoom-in");
lucide!(SCISSORS, "scissors");
lucide!(CLIPBOARD_PASTE, "clipboard-paste");
lucide!(TEXT_SELECT, "text-select");
lucide!(CROP, "crop");
lucide!(WRAP_TEXT, "wrap-text");
lucide!(LETTERS, "a-large-small");

/// Solene's split-sun mark (sunset variant from `solene-logos/`).
pub static SOLENE_LOGO: Icon = Icon::svg(
    "solene-logo",
    include_str!("../../../solene-logos/icon-only/solene-icon-sunset.svg"),
);
