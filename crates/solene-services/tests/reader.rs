//! Runs the reader scripts on small pages under Node. Skipped where Node is
//! not installed.

use solene_services::readability::{
    Article, Direction, EXTRACT_SCRIPT, PROBABLY_READABLE_SCRIPT, ReaderStyle, render_reader_html,
};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(page: &str, script: &str) -> Option<String> {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let name = format!(
        "solene-reader-{}-{page}-{}.js",
        std::process::id(),
        script.len()
    );
    let file: PathBuf = std::env::temp_dir().join(name);
    std::fs::write(&file, script).unwrap();
    let output = Command::new("node")
        .arg(tests.join("minidom.js"))
        .arg(tests.join("pages").join(format!("{page}.html")))
        .arg(&file)
        .output();
    std::fs::remove_file(&file).ok();
    let Ok(output) = output else {
        eprintln!("skipped: node is not installed");
        return None;
    };
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8(output.stdout).unwrap())
}

#[test]
fn news_article_without_its_surroundings() {
    let Some(json) = run("news", EXTRACT_SCRIPT) else {
        return;
    };
    let article = Article::from_json(&json).expect("an article");
    assert_eq!(article.title, "Harbour town gets its ferry back");
    assert_eq!(article.byline, "Mara Lind, Joost Bakker");
    assert_eq!(article.site_name, "The Example Post");
    assert_eq!(
        (article.language.as_str(), article.direction),
        ("en-GB", Direction::LeftToRight)
    );
    assert_eq!(article.published, "2026-12-28T07:30:00Z");
    assert_eq!(
        article.excerpt,
        "After six years the crossing is open again."
    );
    assert!(
        (200..320).contains(&article.word_count),
        "{}",
        article.word_count
    );

    let content = &article.content;
    for part in [
        "<p>The first boat left",
        "<h2>A long wait</h2>",
        "<strong>Some moved.</strong>",
        "href=\"https://news.example/world/older.html\"",
        "src=\"https://news.example/img/ferry.jpg\" alt=\"The ferry\"",
        "<figcaption>The ferry on its first morning.</figcaption>",
        "<blockquote><p>“You notice",
        "<li>Crossings run every forty minutes",
        "<th>First boat</th>",
        "a second boat will follow in 2028.</p>",
    ] {
        assert!(content.contains(part), "missing {part}\n{content}");
    }
    for part in [
        "Advertisement",
        "Read more",
        "Most read",
        "partners",
        "forty years and",
        "Copyright",
        "window.x",
        "onclick",
        "Sport",
        "<h1",
    ] {
        assert!(!content.contains(part), "unexpected {part}\n{content}");
    }
    assert!(render_reader_html(&article, ReaderStyle::default()).contains("28 December 2026"));
}

#[test]
fn layout_tables_and_line_breaks() {
    let Some(json) = run("old-blog", EXTRACT_SCRIPT) else {
        return;
    };
    let article = Article::from_json(&json).expect("an article");
    assert_eq!(article.title, "Notes from the workshop: fixing a clock");
    assert!(
        article.content.contains("<p>Taking it apart was easy."),
        "{}",
        article.content
    );
    assert!(
        article
            .content
            .contains("https://news.example/world/wheel.jpg")
    );
    assert!(!article.content.contains("Archive") && !article.content.contains("<table"));
}

#[test]
fn text_without_spaces() {
    let Some(json) = run("japanese", EXTRACT_SCRIPT) else {
        return;
    };
    let article = Article::from_json(&json).expect("an article");
    assert_eq!(
        (article.title.as_str(), article.language.as_str()),
        ("港の朝", "ja")
    );
    assert_eq!(article.content.matches("<p>").count(), 3);
}

#[test]
fn front_pages_are_not_articles() {
    let Some(json) = run("front-page", EXTRACT_SCRIPT) else {
        return;
    };
    assert_eq!(json, "null");
}

#[test]
fn the_quick_check_agrees() {
    for (page, expected) in [
        ("news", "true"),
        ("japanese", "true"),
        ("front-page", "false"),
    ] {
        if let Some(answer) = run(page, PROBABLY_READABLE_SCRIPT) {
            assert_eq!(answer, expected, "{page}");
        }
    }
}
