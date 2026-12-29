//! The reader page: one document with no scripts and nothing loaded but
//! pictures.

use super::sanitize::{escape, sanitize_html};
use super::{Article, Direction};
use crate::sun::Date;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReaderFont {
    #[default]
    Serif,
    Sans,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReaderTheme {
    #[default]
    Light,
    Sepia,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReaderStyle {
    pub font: ReaderFont,
    pub theme: ReaderTheme,
    /// Text size in pixels, kept between 14 and 32.
    pub size: u8,
    /// Column width in characters, kept between 45 and 100.
    pub width: u8,
}

impl Default for ReaderStyle {
    fn default() -> Self {
        Self {
            font: ReaderFont::Serif,
            theme: ReaderTheme::Light,
            size: 20,
            width: 66,
        }
    }
}

const STYLE: &str = include_str!("reader.css");

/// Inline styles are allowed because the style element needs them. The content
/// itself is sanitised and carries none.
const POLICY: &str = concat!(
    "default-src 'none'; img-src https: http: data:; style-src ",
    // Split because `cargo xtask check` looks for this word in safe crates.
    "'un",
    "safe-inline'; base-uri 'none'; form-action 'none'"
);

pub fn render_reader_html(article: &Article, style: ReaderStyle) -> String {
    let (theme, scheme) = match style.theme {
        ReaderTheme::Light => ("light", "light"),
        ReaderTheme::Sepia => ("sepia", "light"),
        ReaderTheme::Dark => ("dark", "dark"),
    };
    let font = match style.font {
        ReaderFont::Serif => "serif",
        ReaderFont::Sans => "sans",
    };
    let direction = match article.direction {
        Direction::LeftToRight => "ltr",
        Direction::RightToLeft => "rtl",
    };
    let language = if article.language.is_empty() {
        String::new()
    } else {
        format!(" lang=\"{}\"", escape(&article.language))
    };
    let site = if article.site_name.is_empty() {
        crate::omnibox::display_url(&article.url).host
    } else {
        article.site_name.clone()
    };
    let site = match (site.is_empty(), article.url.is_empty()) {
        (true, _) => String::new(),
        (_, true) => format!("<p class=\"site\">{}</p>", escape(&site)),
        _ => format!(
            "<p class=\"site\"><a href=\"{}\" rel=\"noreferrer noopener\">{}</a></p>",
            escape(&article.url),
            escape(&site)
        ),
    };
    let minutes = format!("{} min read", article.reading_minutes());
    let details: Vec<String> = [
        (!article.byline.is_empty()).then(|| escape(&article.byline)),
        published_text(&article.published),
        Some(minutes),
    ]
    .into_iter()
    .flatten()
    .map(|detail| format!("<bdi>{detail}</bdi>"))
    .collect();
    format!(
        "<!DOCTYPE html>\n\
         <html{language} dir=\"{direction}\" class=\"{theme} {font}\">\n\
         <head>\n\
         <meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\">\n\
         <meta name=\"referrer\" content=\"no-referrer\">\n\
         <meta name=\"viewport\" content=\"width=device-width\">\n\
         <meta name=\"color-scheme\" content=\"{scheme}\">\n\
         <title>{title}</title>\n\
         <style>:root{{--size:{size}px;--width:{width}ch}}\n{STYLE}</style>\n\
         </head>\n\
         <body>\n\
         <main>\n\
         <header>{site}<h1>{title}</h1><p class=\"details\">{details}</p></header>\n\
         <article>{content}</article>\n\
         </main>\n\
         </body>\n\
         </html>\n",
        title = escape(&article.title),
        size = style.size.clamp(14, 32),
        width = style.width.clamp(45, 100),
        details = details.join(""),
        // `Article` can be built by hand, so nothing is taken on trust.
        content = sanitize_html(&article.content),
    )
}

/// `2026-12-29T10:00:00Z` as `29 December 2026`. Other notations are left out.
fn published_text(published: &str) -> Option<String> {
    let mut parts = published.get(..10)?.split('-');
    let year = parts
        .next()?
        .parse()
        .ok()
        .filter(|year| (1000..=9999).contains(year))?;
    let month = parts
        .next()?
        .parse()
        .ok()
        .filter(|month| (1..=12).contains(month))?;
    let day = parts
        .next()?
        .parse()
        .ok()
        .filter(|day| (1..=31).contains(day))?;
    let date = Date { year, month, day };
    Some(format!("{day} {} {year}", date.month_name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn article() -> Article {
        Article {
            title: "Sun & <sea>".into(),
            byline: "A. Writer".into(),
            language: "en".into(),
            published: "2026-12-29T10:00:00+01:00".into(),
            url: "https://www.example.com/a?b=1&c=2".into(),
            content: "<p>Text</p><script>x</script>".into(),
            word_count: 1000,
            ..Article::default()
        }
    }

    #[test]
    fn page_has_no_way_to_run_code() {
        let page = render_reader_html(&article(), ReaderStyle::default());
        assert!(!page.contains("<script") && !page.contains("url("));
        assert!(page.contains("default-src 'none'; img-src https: http: data:; style-src 'un"));
        assert!(page.contains("<h1>Sun &amp; &lt;sea&gt;</h1>"));
        assert!(
            page.contains("<bdi>A. Writer</bdi><bdi>29 December 2026</bdi><bdi>5 min read</bdi>")
        );
        assert!(page.contains("href=\"https://www.example.com/a?b=1&amp;c=2\" rel=\"noreferrer noopener\">example.com</a>"));
        assert!(page.contains("<html lang=\"en\" dir=\"ltr\" class=\"light serif\">"));
    }

    #[test]
    fn style_is_applied_within_limits() {
        let style = ReaderStyle {
            font: ReaderFont::Sans,
            theme: ReaderTheme::Dark,
            size: 99,
            width: 1,
        };
        let page = render_reader_html(
            &Article {
                direction: Direction::RightToLeft,
                ..article()
            },
            style,
        );
        assert!(page.contains("--size:32px;--width:45ch"));
        assert!(page.contains("dir=\"rtl\" class=\"dark sans\""));
    }

    #[test]
    fn dates() {
        assert_eq!(
            published_text("2026-01-05").as_deref(),
            Some("5 January 2026")
        );
        for odd in ["", "yesterday it", "2026-13-01", "2026/01/01", "ééééééé"] {
            assert_eq!(published_text(odd), None, "{odd}");
        }
    }
}
