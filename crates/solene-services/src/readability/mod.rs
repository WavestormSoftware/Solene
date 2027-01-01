//! Reader view: scripts that run in the page, and the page made from their
//! result.
//!
//! The scripts share the page's world, so a hostile page can fake their
//! answer. Everything that comes back is therefore sanitized again here.

mod render;
mod sanitize;

pub use render::{ReaderFont, ReaderStyle, ReaderTheme, render_reader_html};

use sanitize::{plain_text, sanitize_html, web_url};
use serde::Deserialize;

/// Evaluates to the JSON for [`Article::from_json`], or `null`.
pub const EXTRACT_SCRIPT: &str = include_str!("extract.js");

/// Evaluates to `true` when the page looks like an article.
pub const PROBABLY_READABLE_SCRIPT: &str = include_str!("probe.js");

const MAX_JSON: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    LeftToRight,
    RightToLeft,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Article {
    pub title: String,
    pub byline: String,
    pub site_name: String,
    /// Language tag such as `nl` or `pt-BR`, empty when unknown.
    pub language: String,
    pub direction: Direction,
    /// As the page wrote it, usually ISO 8601.
    pub published: String,
    pub excerpt: String,
    pub url: String,
    /// Simple HTML without scripts, styles or classes.
    pub content: String,
    pub word_count: u32,
}

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[derive(Default)]
struct RawArticle {
    title: String,
    byline: String,
    site_name: String,
    language: String,
    direction: String,
    published: String,
    excerpt: String,
    url: String,
    content: String,
    word_count: f64,
}

impl Article {
    /// Reads the result of [`EXTRACT_SCRIPT`]. `None` when there is no article.
    pub fn from_json(json: &str) -> Option<Self> {
        if json.len() > MAX_JSON {
            return None;
        }
        let raw: RawArticle = serde_json::from_str::<Option<RawArticle>>(json).ok()??;
        let content = sanitize_html(&raw.content);
        if content.trim().is_empty() {
            return None;
        }
        let tag = raw.language.trim();
        let is_tag = tag.len() <= 35 && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        Some(Self {
            title: plain_text(&raw.title, 500),
            byline: plain_text(&raw.byline, 200),
            site_name: plain_text(&raw.site_name, 100),
            language: if is_tag {
                tag.to_string()
            } else {
                String::new()
            },
            direction: if raw.direction == "rtl" {
                Direction::RightToLeft
            } else {
                Direction::LeftToRight
            },
            published: plain_text(&raw.published, 40),
            excerpt: plain_text(&raw.excerpt, 500),
            url: web_url(&raw.url).unwrap_or_default(),
            content,
            word_count: raw.word_count.clamp(0.0, 10_000_000.0) as u32,
        })
    }

    /// At 230 words a minute, never less than one.
    pub fn reading_minutes(&self) -> u32 {
        self.word_count.div_ceil(230).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_cleans_the_answer() {
        assert_eq!(Article::from_json("null"), None);
        assert_eq!(Article::from_json("{"), None);
        assert_eq!(
            Article::from_json("{\"content\":\"<script>x</script>\"}"),
            None
        );
        let json = r#"{"title":" A\n b\u202e ","language":"en\" onload=x","direction":"rtl","url":"javascript:1",
            "content":"<p onclick=x>Hi</p>","wordCount":461,"unknown":1}"#;
        let article = Article::from_json(json).unwrap();
        assert_eq!(
            (article.title.as_str(), article.content.as_str()),
            ("A b", "<p>Hi</p>")
        );
        assert_eq!((article.language.as_str(), article.url.as_str()), ("", ""));
        assert_eq!(article.direction, Direction::RightToLeft);
        assert_eq!(article.reading_minutes(), 3);
    }
}
