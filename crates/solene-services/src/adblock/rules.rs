//! Syntax check for filter rules, with errors a person can act on.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError {
    /// Counted from 1.
    pub line: usize,
    pub message: String,
}

/// Checks the user's own rules. Empty lines and comments are fine.
pub fn check_rules(text: &str) -> Vec<RuleError> {
    text.lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let message = check_line(line.trim()).err()?;
            Some(RuleError {
                line: index + 1,
                message,
            })
        })
        .collect()
}

const COSMETIC_MARKERS: &[&str] = &[
    "#@$?#", "#@$#", "#@?#", "#@%#", "#@#", "#$?#", "#$#", "#?#", "#%#", "##",
];

const OPTIONS: &[&str] = &[
    "1p",
    "3p",
    "all",
    "badfilter",
    "cname",
    "css",
    "doc",
    "document",
    "ehide",
    "elemhide",
    "empty",
    "first-party",
    "font",
    "frame",
    "generichide",
    "genericblock",
    "ghide",
    "image",
    "important",
    "inline-font",
    "inline-script",
    "match-case",
    "media",
    "mp4",
    "object",
    "other",
    "ping",
    "popunder",
    "popup",
    "script",
    "shide",
    "specifichide",
    "strict1p",
    "strict3p",
    "stylesheet",
    "subdocument",
    "third-party",
    "webrtc",
    "websocket",
    "xhr",
    "xmlhttprequest",
    "beacon",
    "object-subrequest",
    "background",
    "content",
    "extension",
    "jsinject",
    "urlblock",
    "network",
];

const VALUE_OPTIONS: &[&str] = &[
    "app",
    "cookie",
    "csp",
    "denyallow",
    "domain",
    "from",
    "header",
    "ipaddress",
    "method",
    "permissions",
    "reason",
    "redirect",
    "redirect-rule",
    "removeheader",
    "removeparam",
    "replace",
    "requestheader",
    "responseheader",
    "rewrite",
    "to",
    "top",
    "uritransform",
    "urlskip",
    "urltransform",
    "queryprune",
    "hls",
    "jsonprune",
    "referrerpolicy",
    "stealth",
];

pub(super) fn check_line(line: &str) -> Result<(), String> {
    let is_comment = line.starts_with('!')
        || (line.starts_with('[') && line.ends_with(']') && !line.contains('#'))
        || line == "#"
        || line.starts_with("# ")
        || line.starts_with("####");
    if line.is_empty() || is_comment {
        return Ok(());
    }
    if let Some((domains, body)) = split_cosmetic(line) {
        return check_cosmetic(domains, body);
    }
    if is_hosts_line(line) {
        return Ok(());
    }
    check_network(line.strip_prefix("@@").unwrap_or(line))
}

fn split_cosmetic(line: &str) -> Option<(&str, &str)> {
    // `/^shop\d+\.example$/##.ad` names its sites with a regular expression.
    let sites_by_regex = line.starts_with('/').then(|| line.find("/#")).flatten();
    let at = sites_by_regex.map_or_else(|| line.find('#'), |at| Some(at + 1))?;
    let before = &line[..at];
    // Network rules may contain a fragment, domain lists never contain these.
    let is_pattern = before.contains(['/', '|', '^', '=', ' ']) && !before.starts_with('[');
    if is_pattern && sites_by_regex.is_none() {
        return None;
    }
    COSMETIC_MARKERS
        .iter()
        .find_map(|marker| Some((before, line[at..].strip_prefix(marker)?)))
}

/// `0.0.0.0 ads.example`, optionally followed by a comment.
fn is_hosts_line(line: &str) -> bool {
    let line = line.split(" #").next().unwrap_or_default();
    let mut words = line.split_whitespace();
    let address = words
        .next()
        .is_some_and(|w| w.parse::<std::net::IpAddr>().is_ok());
    let hosts: Vec<&str> = words.collect();
    address && !hosts.is_empty() && hosts.iter().all(|host| is_domain(host))
}

fn is_domain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['.', '-'])
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '*'))
}

fn check_domains(list: &str, separator: char) -> Result<(), String> {
    if list.starts_with('/') || list.contains("/,") || list.contains("|/") {
        return Ok(());
    }
    for name in list.split(separator) {
        let bare = name.trim().trim_start_matches('~').trim_end_matches(">>");
        let is_address = bare
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok();
        if !is_domain(bare) && !is_address {
            return Err(if bare.is_empty() {
                "The list of sites has an empty entry.".to_string()
            } else {
                format!("“{bare}” is not a site name.")
            });
        }
    }
    Ok(())
}

fn check_cosmetic(domains: &str, body: &str) -> Result<(), String> {
    if !domains.is_empty() && !domains.starts_with('[') {
        check_domains(domains, ',')?;
    }
    let body = body.trim();
    if body.is_empty() {
        return Err("The rule does not say what to hide.".to_string());
    }
    if let Some(call) = body.strip_prefix("+js(") {
        return if call.ends_with(')') {
            Ok(())
        } else {
            Err("The script call is missing its closing bracket.".to_string())
        };
    }
    if body.starts_with(['{', '}', ',', '>']) || body.ends_with([',', '>']) {
        return Err("The selector is incomplete.".to_string());
    }
    check_balance(body)
}

fn check_balance(text: &str) -> Result<(), String> {
    let mut open = Vec::new();
    let mut quote = None;
    let mut escaped = false;
    for c in text.chars() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match (c, quote) {
            ('\\', _) => escaped = true,
            (c, Some(q)) if c == q => quote = None,
            (_, Some(_)) => {}
            // Text matching such as :has-text(don't) uses quotes freely.
            ('"' | '\'', None) if open.last() == Some(&']') => quote = Some(c),
            ('(', None) => open.push(')'),
            ('[', None) => open.push(']'),
            ('{', None) => open.push('}'),
            (')' | ']' | '}', None) if open.pop() != Some(c) => {
                return Err(format!("There is a “{c}” too many."));
            }
            _ => {}
        }
    }
    match (quote, open.pop()) {
        (Some(quote), _) => Err(format!("A closing {quote} is missing.")),
        (None, Some(missing)) => Err(format!("A closing “{missing}” is missing.")),
        (None, None) => Ok(()),
    }
}

/// Splits off `$options`. A dollar sign inside a regular expression or at the
/// end of the pattern is part of the pattern.
fn split_options(rule: &str) -> (&str, Option<&str>) {
    let from = if rule.starts_with('/') {
        rule.rfind("/$").map_or(rule.len(), |at| at + 1)
    } else {
        0
    };
    let options = rule[from..].match_indices('$').find(|(at, _)| {
        rule[from + at + 1..]
            .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '~' || c == '_')
    });
    match options {
        Some((at, _)) => (&rule[..from + at], Some(&rule[from + at + 1..])),
        None => (rule, None),
    }
}

fn check_network(rule: &str) -> Result<(), String> {
    let (pattern, options) = split_options(rule);
    let mut limited = false;
    if let Some(options) = options {
        limited = check_options(options)?;
    }
    if pattern.len() > 1 && pattern.starts_with('/') && pattern.ends_with('/') {
        return check_regex(&pattern[1..pattern.len() - 1]);
    }
    if pattern.contains(char::is_whitespace) {
        return Err("A rule cannot contain spaces.".to_string());
    }
    if let Some(host) = pattern.strip_prefix("||")
        && host.trim_matches(['^', '|', '*']).is_empty()
        && !limited
    {
        return Err("The site name after || is missing.".to_string());
    }
    let letters = pattern.chars().filter(|c| c.is_alphanumeric()).count();
    if letters < 2 && !limited {
        return Err("This rule would match almost everything.".to_string());
    }
    Ok(())
}

/// Returns whether an option narrows the rule down.
fn check_options(options: &str) -> Result<bool, String> {
    let mut limited = false;
    let mut rest = options;
    while !rest.is_empty() {
        let mut end = rest.len();
        for (at, _) in rest.match_indices(',') {
            if !rest[..at].ends_with('\\') {
                end = at;
                break;
            }
        }
        let option = rest[..end].trim();
        rest = rest.get(end + 1..).unwrap_or_default();
        let (name, value) = match option.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (option, None),
        };
        let bare = name.trim_start_matches('~').to_ascii_lowercase();
        if VALUE_OPTIONS.contains(&bare.as_str()) {
            limited = true;
            match (bare.as_str(), value) {
                ("domain" | "from" | "to" | "denyallow", None | Some("")) => {
                    return Err(format!("“{bare}=” needs at least one site."));
                }
                ("domain" | "from" | "to" | "denyallow", Some(sites)) => check_domains(sites, '|')?,
                // The value may hold anything, further commas included.
                (
                    "replace" | "uritransform" | "urltransform" | "csp" | "permissions" | "hls"
                    | "jsonprune",
                    _,
                ) => break,
                _ => {}
            }
        } else if OPTIONS.contains(&bare.as_str()) {
            limited |= bare != "important" && bare != "match-case";
        } else if !bare.is_empty() && bare.bytes().all(|b| b == b'_') {
            // Underscores are a readable way to end a pattern.
        } else {
            return Err(format!("“{name}” is not a known option."));
        }
    }
    Ok(limited)
}

fn check_regex(pattern: &str) -> Result<(), String> {
    if pattern.is_empty() || pattern == ".*" {
        return Err("This rule would match almost everything.".to_string());
    }
    let (mut groups, mut class, mut escaped) = (0i32, false, false);
    for c in pattern.chars() {
        if std::mem::take(&mut escaped) {
            continue;
        }
        match c {
            '\\' => escaped = true,
            '[' => class = true,
            ']' => class = false,
            '(' if !class => groups += 1,
            ')' if !class => groups -= 1,
            _ => {}
        }
        if groups < 0 {
            break;
        }
    }
    if groups != 0 || class || escaped {
        return Err("The brackets in the regular expression do not match up.".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    #[test]
    fn good_rules() {
        for rule in [
            "",
            "! comment",
            "[Adblock Plus 2.0]",
            "||ads.example^",
            "||ads.example^$third-party",
            "@@||good.example^$document",
            "||a.example^$script,domain=b.example|~c.example",
            "/banner/*/ad.",
            "/ads[0-9]+\\.js/",
            "/^https?:\\/\\/(a|b)$/$script",
            "|https://x.example/ad|",
            "example.com##.ad",
            "##.ad-banner",
            "a.example,~b.a.example#@#.ad",
            "example.com##div[title=\"a]b\"]",
            "example.com##+js(set, foo, true)",
            "example.com#?#div:has-text(don't)",
            "&ad_box=",
            "0.0.0.0 ads.example",
            "*$script,domain=a.example",
            "||a.example^$removeparam=utm_source",
            "||a.example/x$replace=/a,b/c/",
            "example.com##^script:has-text(ad)",
            "||a.example^$_,xhr",
            "/^shop[0-9]+\\.example$/##div > a[href]",
            "a.example>>##.ad",
        ] {
            assert_eq!(check_line(rule), Ok(()), "{rule}");
        }
    }

    #[test]
    fn bad_rules_name_the_line() {
        let text = "! mine\n||ads.example^\n||\n*\nexample.com##\nexample.com##div[a\n||a.example^$scirpt\n||a.example^$domain=\nbad site##.ad\n/(ab/\nhello there\nexample.com##.a)\n";
        let lines: Vec<usize> = check_rules(text).iter().map(|error| error.line).collect();
        assert_eq!(lines, [3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        assert_eq!(
            check_rules("\n||a.example^$scirpt")[0],
            RuleError {
                line: 2,
                message: "“scirpt” is not a known option.".to_string(),
            }
        );
    }

    #[test]
    fn junk_is_safe() {
        let parts = [
            "|", "||", "$", "#", "##", "@@", "/", "\\", "[", "(", ")", "é", ",", "=", "domain",
            "a.b", "~", " ",
        ];
        let mut g = Gen::new(14);
        for _ in 0..30_000 {
            check_rules(&g.text(&parts, 12));
        }
    }
}
