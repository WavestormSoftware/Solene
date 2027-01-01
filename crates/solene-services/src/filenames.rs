//! Names for downloads: safe, unique, and honest about risky types.

use crate::url::{self, is_deceptive, percent_decode};
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// Leaves room for ` (999)` and `.part` below the usual limit of 255 bytes.
const MAX_BYTES: usize = 240;

const MIME_EXTENSIONS: &[(&str, &str)] = &[
    ("application/epub+zip", "epub"),
    ("application/gzip", "gz"),
    ("application/json", "json"),
    ("application/msword", "doc"),
    ("application/pdf", "pdf"),
    ("application/rtf", "rtf"),
    ("application/vnd.debian.binary-package", "deb"),
    ("application/vnd.ms-excel", "xls"),
    ("application/vnd.oasis.opendocument.spreadsheet", "ods"),
    ("application/vnd.oasis.opendocument.text", "odt"),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pptx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsx",
    ),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "docx",
    ),
    ("application/x-7z-compressed", "7z"),
    ("application/x-bzip2", "bz2"),
    ("application/x-iso9660-image", "iso"),
    ("application/x-tar", "tar"),
    ("application/x-xz", "xz"),
    ("application/xml", "xml"),
    ("application/zip", "zip"),
    ("application/zstd", "zst"),
    ("audio/flac", "flac"),
    ("audio/mp4", "m4a"),
    ("audio/mpeg", "mp3"),
    ("audio/ogg", "ogg"),
    ("audio/wav", "wav"),
    ("font/woff2", "woff2"),
    ("image/avif", "avif"),
    ("image/gif", "gif"),
    ("image/jpeg", "jpg"),
    ("image/jxl", "jxl"),
    ("image/png", "png"),
    ("image/svg+xml", "svg"),
    ("image/webp", "webp"),
    ("text/calendar", "ics"),
    ("text/css", "css"),
    ("text/csv", "csv"),
    ("text/html", "html"),
    ("text/markdown", "md"),
    ("text/plain", "txt"),
    ("video/mp4", "mp4"),
    ("video/webm", "webm"),
    ("video/x-matroska", "mkv"),
];

/// Picks a file name from what the server and the address say. Always returns
/// one plain, visible path component.
pub fn download_name(url: &str, disposition: Option<&str>, mime: Option<&str>) -> String {
    let from_url = || {
        let parts = url::split(url)
            .filter(|parts| matches!(parts.scheme, "http" | "https" | "ftp" | "file"))?;
        let path = parts.rest.split(['?', '#']).next()?;
        let last = path.trim_end_matches('/').rsplit('/').next()?;
        Some(String::from_utf8_lossy(&percent_decode(last)).into_owned())
    };
    let mut name = disposition
        .and_then(disposition_name)
        .map(|name| sanitize(&name))
        .filter(|name| !name.is_empty())
        .or_else(|| {
            from_url()
                .map(|name| sanitize(&name))
                .filter(|name| !name.is_empty())
        })
        .unwrap_or_else(|| "download".to_string());
    if !has_extension(&name) {
        let mime = mime
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if let Some((_, extension)) = MIME_EXTENSIONS.iter().find(|(known, _)| *known == mime) {
            name = format!("{name}.{extension}");
        }
    }
    shorten(&name)
}

/// The file name in a `Content-Disposition` header. The `filename*` form wins.
fn disposition_name(header: &str) -> Option<String> {
    let mut plain = None;
    for (name, value) in header_parameters(header) {
        if name == "filename*" {
            let mut pieces = value.splitn(3, '\'');
            let (charset, _, encoded) = (pieces.next()?, pieces.next(), pieces.next());
            if let Some(encoded) = encoded {
                let bytes = percent_decode(encoded);
                return Some(if charset.eq_ignore_ascii_case("iso-8859-1") {
                    bytes.iter().map(|b| char::from(*b)).collect()
                } else {
                    String::from_utf8_lossy(&bytes).into_owned()
                });
            }
        } else if name == "filename" && plain.is_none() {
            // Many servers percent-encode here although they should not.
            let decoded =
                String::from_utf8(percent_decode(&value)).unwrap_or_else(|_| value.clone());
            plain = Some(decoded);
        }
    }
    plain
}

fn header_parameters(header: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = header.chars().peekable();
    // The disposition type itself.
    while chars.next_if(|c| *c != ';').is_some() {}
    while chars.next().is_some() {
        let mut name = String::new();
        while let Some(c) = chars.next_if(|c| !matches!(c, '=' | ';')) {
            name.push(c);
        }
        let mut value = String::new();
        if chars.next_if_eq(&'=').is_some() {
            while chars.next_if_eq(&' ').is_some() {}
            if chars.next_if_eq(&'"').is_some() {
                while let Some(c) = chars.next().filter(|c| *c != '"') {
                    // Old Windows servers send whole paths with backslashes.
                    let escaped = c == '\\' && matches!(chars.peek(), Some('"' | '\\'));
                    value.push(if escaped {
                        chars.next().unwrap_or(c)
                    } else {
                        c
                    });
                }
            }
            while let Some(c) = chars.next_if(|c| *c != ';') {
                value.push(c);
            }
        }
        out.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
    }
    out
}

/// One visible path component, or empty when nothing usable is left.
pub fn sanitize(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .filter(|c| !is_deceptive(*c))
        .map(|c| match c {
            // Not allowed on FAT and NTFS, where downloads are often copied.
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_whitespace() => ' ',
            c => c,
        })
        .collect();
    // No hidden files, and no names that look like options.
    let clean = clean
        .trim_start_matches(|c: char| c == '.' || c == '-' || c.is_whitespace())
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = clean
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let numbered = |prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT");
    if reserved {
        format!("_{clean}")
    } else {
        clean.to_string()
    }
}

fn has_extension(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty()
            && (1..=10).contains(&extension.len())
            && extension.bytes().all(|b| b.is_ascii_alphanumeric())
            && extension.bytes().any(|b| b.is_ascii_alphabetic())
    }) || name.to_ascii_lowercase().ends_with(".7z")
}

/// Splits before the extension, keeping `.tar.gz` and the like together.
fn split_name(name: &str) -> (&str, &str) {
    if !has_extension(name) {
        return (name, "");
    }
    let last = name.rfind('.').unwrap_or(name.len());
    match name[..last].rfind('.') {
        Some(tar) if tar > 0 && name[tar..last].eq_ignore_ascii_case(".tar") => name.split_at(tar),
        _ => name.split_at(last),
    }
}

fn shorten(name: &str) -> String {
    if name.len() <= MAX_BYTES {
        return name.to_string();
    }
    let (stem, extension) = split_name(name);
    let mut end = MAX_BYTES - extension.len();
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{extension}", stem[..end].trim_end())
}

/// The name itself for 0, else `name (1).ext` and so on.
pub fn numbered(name: &str, count: u32) -> String {
    if count == 0 {
        return name.to_string();
    }
    let (stem, extension) = split_name(name);
    format!("{stem} ({count}){extension}")
}

/// Creates a new file, as `name (1).ext` and so on when the name is taken.
/// Never opens or follows something that already exists.
pub fn create_unique(dir: &Path, name: &str) -> io::Result<(File, PathBuf)> {
    let name = shorten(&sanitize(name));
    let name = if name.is_empty() { "download" } else { &name };
    for count in 0..10_000 {
        let candidate = dir.join(numbered(name, count));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((file, candidate)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "too many files with this name",
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    None,
    /// Runs code when opened.
    Program,
    /// Pretends to be a document: `invoice.pdf.exe`.
    Disguised,
    /// A document that can carry code, such as an office macro.
    ActiveDocument,
}

const PROGRAMS: &[&str] = &[
    "apk",
    "app",
    "appimage",
    "bash",
    "bat",
    "bin",
    "cmd",
    "com",
    "command",
    "cpl",
    "csh",
    "deb",
    "desktop",
    "dll",
    "dmg",
    "elf",
    "exe",
    "fish",
    "flatpakref",
    "flatpakrepo",
    "gadget",
    "hta",
    "inf",
    "jar",
    "jnlp",
    "js",
    "jse",
    "ksh",
    "lnk",
    "msi",
    "msix",
    "msp",
    "pif",
    "pkg",
    "pl",
    "ps1",
    "py",
    "pyw",
    "pyz",
    "rb",
    "reg",
    "rpm",
    "run",
    "scf",
    "scr",
    "service",
    "sh",
    "snap",
    "so",
    "url",
    "vbe",
    "vbs",
    "wsf",
    "xpi",
    "zsh",
];
const ACTIVE_DOCUMENTS: &[&str] = &[
    "chm", "docm", "dotm", "htm", "html", "mht", "mhtml", "potm", "ppam", "ppsm", "pptm", "svg",
    "xhtml", "xlam", "xlsm", "xltm",
];
const DOCUMENTS: &[&str] = &[
    "avi", "csv", "doc", "docx", "epub", "gif", "jpeg", "jpg", "mkv", "mov", "mp3", "mp4", "odt",
    "pdf", "png", "ppt", "pptx", "rtf", "txt", "wav", "webp", "xls", "xlsx",
];
const ARCHIVES: &[&str] = &[
    "7z", "ace", "arj", "cab", "gz", "img", "iso", "rar", "vhd", "vhdx", "xz", "zip",
];

/// Judges a download by name and type, for a warning before it is opened.
pub fn risk(name: &str, mime: Option<&str>) -> Risk {
    let lower = name.trim_end_matches(['.', ' ']).to_lowercase();
    // `photo.jpg      .exe` hides the end of the name with spaces.
    let mut extensions = lower.rsplit('.').map(str::trim);
    let last = extensions
        .next()
        .filter(|last| *last != lower)
        .unwrap_or_default();
    let before = extensions.next().unwrap_or_default();
    let is_program = PROGRAMS.contains(&last);
    if (is_program || ARCHIVES.contains(&last) || ACTIVE_DOCUMENTS.contains(&last))
        && DOCUMENTS.contains(&before)
    {
        return Risk::Disguised;
    }
    let mime = mime
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let program_type = matches!(
        mime.as_str(),
        "application/x-executable"
            | "application/x-sharedlib"
            | "application/x-pie-executable"
            | "application/x-msdownload"
            | "application/vnd.microsoft.portable-executable"
            | "application/x-msdos-program"
            | "application/x-sh"
            | "application/x-shellscript"
            | "text/x-shellscript"
            | "application/x-desktop"
            | "application/java-archive"
            | "application/vnd.appimage"
            | "application/vnd.debian.binary-package"
            | "application/x-rpm"
            | "application/vnd.android.package-archive"
    );
    if program_type && DOCUMENTS.contains(&last) {
        Risk::Disguised
    } else if is_program || program_type {
        Risk::Program
    } else if ACTIVE_DOCUMENTS.contains(&last) {
        Risk::ActiveDocument
    } else {
        Risk::None
    }
}

/// `999 B`, `1.4 MB`, `12 GB`, in powers of 1000 as file managers count.
pub fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["kB", "MB", "GB", "TB", "PB", "EB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    if value < 9.95 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

pub fn speed_text(bytes_per_second: u64) -> String {
    format!("{}/s", size_text(bytes_per_second))
}

/// `8 s left`, `3 min left`, `2 h 5 min left`. `None` without progress.
pub fn time_left_text(remaining: u64, bytes_per_second: u64) -> Option<String> {
    if bytes_per_second == 0 {
        return None;
    }
    let seconds = remaining.div_ceil(bytes_per_second);
    let minutes = seconds.div_ceil(60);
    Some(match seconds {
        0..60 => format!("{seconds} s left"),
        60..3541 => format!("{minutes} min left"),
        _ if minutes >= 1440 => "more than a day left".to_string(),
        _ if minutes.is_multiple_of(60) => format!("{} h left", minutes / 60),
        _ => format!("{} h {} min left", minutes / 60, minutes % 60),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::{Gen, TempDir};
    use std::io::Write;

    #[test]
    fn names() {
        for (url, disposition, mime, expected) in [
            (
                "https://a.com/files/report.pdf?x=1",
                None,
                None,
                "report.pdf",
            ),
            ("https://a.com/My%20file.zip", None, None, "My file.zip"),
            (
                "https://a.com/",
                None,
                Some("application/pdf"),
                "download.pdf",
            ),
            (
                "https://a.com/get",
                Some("attachment; filename=\"a \\\"b\\\".txt\""),
                None,
                "a _b_.txt",
            ),
            (
                "https://a.com/get",
                Some("attachment; filename=x.txt; filename*=UTF-8''na%C3%AFve.txt"),
                None,
                "naïve.txt",
            ),
            (
                "https://a.com/get",
                Some("attachment; filename=\"C:\\dir\\x.doc\""),
                None,
                "x.doc",
            ),
            (
                "https://a.com/get",
                Some("attachment; filename=\"../../.bashrc\""),
                None,
                "bashrc",
            ),
            (
                "https://a.com/x%2F..%2F..%2Fetc%2Fpasswd",
                None,
                None,
                "passwd",
            ),
            (
                "https://a.com/get",
                Some("inline"),
                Some("image/png; q=1"),
                "get.png",
            ),
            (
                "https://a.com/v1.2",
                None,
                Some("application/zip"),
                "v1.2.zip",
            ),
            ("https://a.com/con.txt", None, None, "_con.txt"),
            ("https://a.com/-rf", None, None, "rf"),
            (
                "https://a.com/photo%E2%80%AEgnp.exe",
                None,
                None,
                "photognp.exe",
            ),
            (
                "data:text/plain,hi",
                None,
                Some("text/plain"),
                "download.txt",
            ),
            ("https://a.com/..", None, None, "download"),
        ] {
            assert_eq!(
                download_name(url, disposition, mime),
                expected,
                "{url} {disposition:?}"
            );
        }
    }

    #[test]
    fn any_input_gives_a_safe_component() {
        let parts = [
            "/",
            "\\",
            "..",
            ".",
            "a",
            "é",
            "\u{202e}",
            "\0",
            "\n",
            "%2F",
            "%00",
            "\"",
            ";",
            "filename",
            "*",
            "=",
            "UTF-8''",
            " ",
            ":",
            "日本語日本語",
        ];
        let mut g = Gen::new(18);
        for _ in 0..10_000 {
            let header = format!("attachment; filename={}", g.text(&parts, 60));
            let name = download_name(
                &format!("https://a/{}", g.text(&parts, 60)),
                Some(&header),
                Some("image/png"),
            );
            assert!(!name.is_empty() && name.len() <= MAX_BYTES, "{name:?}");
            assert!(
                !name.starts_with(['.', '-', ' ']) && !name.contains(['/', '\\', '\0', '\n']),
                "{name:?}"
            );
            assert_eq!(Path::new(&name).components().count(), 1);
            risk(&name, Some(&header));
        }
    }

    #[test]
    fn existing_files_are_never_touched() {
        let dir = TempDir::new("names");
        let (mut file, first) = create_unique(dir.path(), "a.tar.gz").unwrap();
        file.write_all(b"one").unwrap();
        let (_, second) = create_unique(dir.path(), "a.tar.gz").unwrap();
        assert_eq!(second.file_name().unwrap(), "a (1).tar.gz");
        assert_eq!(std::fs::read(first).unwrap(), b"one");
        #[cfg(unix)]
        std::os::unix::fs::symlink("/nonexistent/target", dir.path().join("b.txt")).unwrap();
        #[cfg(not(unix))]
        std::fs::write(dir.path().join("b.txt"), "").unwrap();
        let (_, path) = create_unique(dir.path(), "b.txt").unwrap();
        assert_eq!(path.file_name().unwrap(), "b (1).txt");
        let (_, path) = create_unique(dir.path(), "../../c").unwrap();
        assert_eq!(path, dir.path().join("c"));
        let long = format!("{}.pdf", "é".repeat(300));
        let (_, path) = create_unique(dir.path(), &long).unwrap();
        assert!(path.to_str().unwrap().ends_with("é.pdf"));
        assert!(create_unique(&dir.path().join("missing"), "x").is_err());
    }

    #[test]
    fn risky_types() {
        for (name, mime, expected) in [
            ("photo.jpg", None, Risk::None),
            ("setup.EXE", None, Risk::Program),
            ("run.sh", None, Risk::Program),
            ("app.desktop", None, Risk::Program),
            ("invoice.pdf.exe", None, Risk::Disguised),
            ("photo.jpg      .scr", None, Risk::Disguised),
            ("scan.pdf.zip", None, Risk::Disguised),
            ("source.tar.gz", None, Risk::None),
            ("my.archive.zip", None, Risk::None),
            ("sheet.xlsm", None, Risk::ActiveDocument),
            ("tool", Some("application/x-executable"), Risk::Program),
            (
                "photo.png",
                Some("application/x-msdownload"),
                Risk::Disguised,
            ),
            ("sh", None, Risk::None),
        ] {
            assert_eq!(risk(name, mime), expected, "{name}");
        }
    }

    #[test]
    fn numbers_as_text() {
        for (bytes, text) in [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1.0 kB"),
            (1_440_000, "1.4 MB"),
            (999_999, "1.0 MB"),
            (12_345_678_900, "12 GB"),
            (u64::MAX, "18 EB"),
        ] {
            assert_eq!(size_text(bytes), text);
        }
        assert_eq!(speed_text(2_500_000), "2.5 MB/s");
        for (left, text) in [
            (8, "8 s left"),
            (170, "3 min left"),
            (7500, "2 h 5 min left"),
            (3600, "1 h left"),
            (90_000, "more than a day left"),
        ] {
            assert_eq!(time_left_text(left * 10, 10).as_deref(), Some(text));
        }
        assert_eq!(time_left_text(5, 0), None);
    }
}
