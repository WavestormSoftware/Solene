//! Links without tracking parameters, and HTTPS upgrades.

use super::classify::ipv4;
use super::tld;
use crate::url::{self, Parts};

/// Parameters that only identify a click, a campaign or a sender.
const TRACKING: &[&str] = &[
    "__hsfp",
    "__hssc",
    "__hstc",
    "__s",
    "_branch_match_id",
    "_branch_referrer",
    "_gl",
    "_hsenc",
    "_hsmi",
    "_kx",
    "_openstat",
    "_ke",
    "dclid",
    "ef_id",
    "epik",
    "fb_action_ids",
    "fb_action_types",
    "fb_ref",
    "fb_source",
    "fbclid",
    "gad_campaignid",
    "gad_source",
    "gbraid",
    "gclid",
    "gclsrc",
    "hsctatracking",
    "igsh",
    "igshid",
    "irclickid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "mibextid",
    "mkt_tok",
    "msclkid",
    "oly_anon_id",
    "oly_enc_id",
    "rb_clickid",
    "s_cid",
    "s_kwcid",
    "srsltid",
    "ttclid",
    "twclid",
    "vero_conv",
    "vero_id",
    "wbraid",
    "wickedid",
    "yclid",
    "ysclid",
];

const TRACKING_PREFIXES: &[&str] = &[
    "utm_",
    "mtm_",
    "pk_campaign",
    "pk_kwd",
    "pk_source",
    "pk_medium",
    "hsa_",
    "at_custom",
    "at_medium",
    "at_campaign",
];

/// Parameters that track on one site but may matter elsewhere.
const SITE_TRACKING: &[(&str, &[&str])] = &[
    ("youtube.com", &["si", "feature", "pp"]),
    ("youtu.be", &["si", "feature"]),
    ("spotify.com", &["si", "context"]),
    ("twitter.com", &["s", "t", "ref_src", "ref_url"]),
    ("x.com", &["s", "t", "ref_src", "ref_url"]),
    ("reddit.com", &["share_id", "rdt"]),
    (
        "tiktok.com",
        &["_r", "_t", "is_from_webapp", "sender_device"],
    ),
    ("linkedin.com", &["trk", "trackingid", "lipi"]),
    ("bing.com", &["cvid", "form", "qs", "sk"]),
    ("google.com", &["ved", "ei", "sca_esv", "gs_lp", "sclient"]),
    ("aliexpress.com", &["spm", "scm", "pvid"]),
];

fn is_tracking(host: &str, pair: &str) -> bool {
    let name = pair
        .split('=')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    TRACKING.contains(&name.as_str())
        || TRACKING_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
        || SITE_TRACKING.iter().any(|(site, names)| {
            let site_matches = host
                .strip_suffix(site)
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
            site_matches && names.contains(&name.as_str())
        })
}

/// The same link without tracking parameters. Anything else stays byte for byte.
pub fn clean_link(link: &str) -> String {
    let Some(parts) = url::split(link).filter(Parts::is_web) else {
        return link.to_string();
    };
    let host = parts.host.to_ascii_lowercase();
    let keep = |list: &str| -> String {
        let kept: Vec<&str> = list
            .split('&')
            .filter(|pair| !is_tracking(&host, pair))
            .collect();
        kept.join("&")
    };
    let head = &link[..link.len() - parts.rest.len()];
    let (before_hash, fragment) = match parts.rest.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (parts.rest, None),
    };
    let mut out = format!("{head}{before_hash}");
    if let Some((path, query)) = before_hash.split_once('?') {
        let kept = keep(query);
        out = format!("{head}{path}");
        if !kept.is_empty() || query.is_empty() {
            out.push('?');
            out.push_str(&kept);
        }
    }
    if let Some(fragment) = fragment {
        let kept = if fragment.contains('=') {
            keep(fragment)
        } else {
            fragment.to_string()
        };
        if !kept.is_empty() || fragment.is_empty() {
            out.push('#');
            out.push_str(&kept);
        }
    }
    out
}

/// Runs only on this machine or network, where certificates are rare.
pub(super) fn is_local_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let last = host.rsplit('.').next().unwrap_or_default();
    host.starts_with('[')
        || ipv4(&host).is_some()
        || !host.contains('.')
        || tld::is_private_tld(last)
}

/// The HTTPS form of a public HTTP address, or `None` when there is nothing to
/// upgrade.
pub fn upgrade_https(link: &str) -> Option<String> {
    let parts = url::split(link)?;
    if !parts.scheme.eq_ignore_ascii_case("http") || is_local_host(parts.host) {
        return None;
    }
    if parts.port.is_some_and(|port| port != "80") {
        return None;
    }
    let user = parts
        .userinfo
        .map(|user| format!("{user}@"))
        .unwrap_or_default();
    Some(format!("https://{user}{}{}", parts.host, parts.rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    #[test]
    fn strips_only_trackers() {
        for (link, expected) in [
            (
                "https://a.com/?utm_source=x&id=3&fbclid=y",
                "https://a.com/?id=3",
            ),
            ("https://a.com/p?UTM_Medium=x", "https://a.com/p"),
            (
                "https://a.com/p?b=1&a=%20&b=2#top",
                "https://a.com/p?b=1&a=%20&b=2#top",
            ),
            ("https://a.com/p#utm_source=rss", "https://a.com/p"),
            (
                "https://a.com/#/route?gclid=1",
                "https://a.com/#/route?gclid=1",
            ),
            (
                "https://youtu.be/abc?si=xyz&t=30",
                "https://youtu.be/abc?t=30",
            ),
            (
                "https://www.youtube.com/watch?v=abc&si=q",
                "https://www.youtube.com/watch?v=abc",
            ),
            (
                "https://netflix.com/?s=1&t=2",
                "https://netflix.com/?s=1&t=2",
            ),
            ("https://a.com/?", "https://a.com/?"),
            ("mailto:a@b.c?utm_source=x", "mailto:a@b.c?utm_source=x"),
        ] {
            assert_eq!(clean_link(link), expected);
        }
    }

    #[test]
    fn cleaning_twice_changes_nothing() {
        let mut g = Gen::new(6);
        for _ in 0..5000 {
            let link = format!(
                "https://a.com{}",
                g.text(&["/", "?", "&", "=", "#", "utm_x", "gclid", "id", "%"], 14)
            );
            let once = clean_link(&link);
            assert_eq!(clean_link(&once), once, "{link}");
            assert!(once.len() <= link.len());
        }
    }

    #[test]
    fn upgrades_public_sites_only() {
        assert_eq!(
            upgrade_https("http://a.com/x").as_deref(),
            Some("https://a.com/x")
        );
        assert_eq!(
            upgrade_https("http://a.com:80/").as_deref(),
            Some("https://a.com/")
        );
        for link in [
            "https://a.com/",
            "http://localhost/",
            "http://192.168.0.1/",
            "http://nas/",
            "http://a.com:8080/",
            "http://[::1]/",
            "http://printer.local/",
            "file:///x",
        ] {
            assert_eq!(upgrade_https(link), None, "{link}");
        }
    }
}
