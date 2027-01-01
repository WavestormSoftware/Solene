//! The proxy the user set for the whole system.

use super::Cmd;
#[cfg(not(windows))]
use super::Desktop;
use std::net::IpAddr;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    /// `http`, `https`, `socks4` or `socks5`.
    pub scheme: String,
    pub host: String,
    pub port: u16,
}

impl Proxy {
    /// Reads `http://user@proxy:3128/`, `proxy:3128` and KDE's `http://proxy 3128`.
    fn parse(text: &str, default_scheme: &str) -> Option<Self> {
        let text = text.trim();
        let (scheme, rest) = text.split_once("://").unwrap_or((default_scheme, text));
        let scheme = match scheme.to_ascii_lowercase().as_str() {
            "socks" | "socks5" | "socks5h" => "socks5",
            "socks4" | "socks4a" => "socks4",
            "http" => "http",
            "https" => "https",
            _ => return None,
        };
        let authority = rest.split('/').next()?;
        let host_port = authority.rsplit('@').next()?.trim().replace(' ', ":");
        let (host, port) = crate::url::split_port(&host_port);
        let port = match port {
            Some(port) => port.parse().ok().filter(|port| *port > 0)?,
            None => match scheme {
                "http" => 80,
                "https" => 443,
                _ => 1080,
            },
        };
        let valid =
            !host.is_empty() && !host.contains(|c: char| c.is_whitespace() || c.is_control());
        valid.then(|| Self {
            scheme: scheme.to_string(),
            host: host.to_string(),
            port,
        })
    }

    pub fn url(&self) -> String {
        format!("{}://{}:{}", self.scheme, self.host, self.port)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProxySettings {
    pub http: Option<Proxy>,
    pub https: Option<Proxy>,
    /// For everything without a proxy of its own.
    pub socks: Option<Proxy>,
    /// Hosts to reach directly.
    pub bypass: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SystemProxy {
    #[default]
    Direct,
    Manual(ProxySettings),
    /// Address of a configuration script.
    Script(String),
    /// Find a configuration script on the network.
    AutoDetect,
}

impl ProxySettings {
    fn into_system(self) -> SystemProxy {
        if self.http.is_none() && self.https.is_none() && self.socks.is_none() {
            SystemProxy::Direct
        } else {
            SystemProxy::Manual(self)
        }
    }

    pub fn proxy_for(&self, scheme: &str, host: &str) -> Option<&Proxy> {
        if self.bypasses(host) {
            return None;
        }
        let own = match scheme {
            "http" | "ws" => self.http.as_ref(),
            "https" | "wss" => self.https.as_ref(),
            _ => None,
        };
        own.or(self.socks.as_ref())
    }

    /// `example.com` covers its subdomains, `10.0.0.0/8` a network, `<local>`
    /// names without a dot. This computer itself is always reached directly.
    pub fn bypasses(&self, host: &str) -> bool {
        let host = host
            .trim_matches(['[', ']'])
            .trim_end_matches('.')
            .to_ascii_lowercase();
        let address: Option<IpAddr> = host.parse().ok();
        if host == "localhost"
            || host.ends_with(".localhost")
            || address.is_some_and(|ip| ip.is_loopback())
        {
            return true;
        }
        self.bypass.iter().any(|rule| {
            let rule = rule.trim().to_ascii_lowercase();
            if rule == "*" || (rule == "<local>" && address.is_none() && !host.contains('.')) {
                return true;
            }
            if let (Some(ip), Some((network, bits))) = (address, rule.split_once('/')) {
                return in_network(ip, network, bits);
            }
            let name = rule
                .trim_start_matches('*')
                .trim_start_matches('.')
                .trim_matches(['[', ']']);
            !name.is_empty()
                && host
                    .strip_suffix(name)
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
    }
}

fn in_network(ip: IpAddr, network: &str, bits: &str) -> bool {
    let (Ok(network), Ok(bits)) = (
        network.trim_matches(['[', ']']).parse::<IpAddr>(),
        bits.parse::<u32>(),
    ) else {
        return false;
    };
    let same = |a: u128, b: u128, width: u32| {
        bits <= width && (bits == 0 || (a ^ b) >> (width - bits) == 0)
    };
    match (ip, network) {
        (IpAddr::V4(a), IpAddr::V4(b)) => same(u32::from(a).into(), u32::from(b).into(), 32),
        (IpAddr::V6(a), IpAddr::V6(b)) => same(a.into(), b.into(), 128),
        _ => false,
    }
}

fn split_hosts(text: &str) -> Vec<String> {
    text.split([',', ' ', ';'])
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .map(String::from)
        .collect()
}

/// Reads `http_proxy`, `https_proxy`, `all_proxy` and `no_proxy`, lowercase
/// first.
pub fn proxy_from_env(get: impl Fn(&str) -> Option<String>) -> SystemProxy {
    let read = |name: &str| {
        get(name)
            .filter(|value| !value.trim().is_empty())
            .or_else(|| get(&name.to_ascii_uppercase()))
            .unwrap_or_default()
    };
    let all = Proxy::parse(&read("all_proxy"), "http");
    let is_socks = |proxy: &Proxy| proxy.scheme.starts_with("socks");
    let web = all.clone().filter(|proxy| !is_socks(proxy));
    ProxySettings {
        http: Proxy::parse(&read("http_proxy"), "http").or_else(|| web.clone()),
        https: Proxy::parse(&read("https_proxy"), "http").or(web),
        socks: all.filter(is_socks),
        bypass: split_hosts(&read("no_proxy")),
    }
    .into_system()
}

pub fn gnome_proxy_query() -> Cmd {
    Cmd::new("gsettings", ["list-recursively", "org.gnome.system.proxy"])
}

/// Reads the answer to [`gnome_proxy_query`].
pub fn parse_gnome_proxy(text: &str) -> SystemProxy {
    let raw = |schema: &str, key: &str| -> String {
        let prefix = format!("org.gnome.system.proxy{schema} {key} ");
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix(prefix.as_str()));
        line.unwrap_or_default().trim().to_string()
    };
    let string = |schema: &str, key: &str| raw(schema, key).trim_matches(['\'', '"']).to_string();
    match string("", "mode").as_str() {
        "auto" => match string("", "autoconfig-url") {
            script if script.is_empty() => SystemProxy::AutoDetect,
            script => SystemProxy::Script(script),
        },
        "manual" => {
            let proxy = |schema: &str, scheme: &str| {
                let port = string(schema, "port")
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port > 0)?;
                Proxy::parse(&format!("{}:{port}", string(schema, "host")), scheme)
            };
            let hosts = raw("", "ignore-hosts");
            let hosts: Vec<String> = hosts
                .trim_start_matches("@as ")
                .trim_matches(['[', ']'])
                .split(',')
                .map(|host| host.trim().trim_matches(['\'', '"']).to_string())
                .filter(|host| !host.is_empty())
                .collect();
            ProxySettings {
                http: proxy(".http", "http"),
                https: proxy(".https", "http"),
                socks: proxy(".socks", "socks5"),
                bypass: hosts,
            }
            .into_system()
        }
        _ => SystemProxy::Direct,
    }
}

/// Reads KDE's `kioslaverc`. Mode 4 means the environment variables, looked up
/// through `get`.
pub fn parse_kde_proxy(text: &str, get: impl Fn(&str) -> Option<String>) -> SystemProxy {
    let mut in_section = false;
    let mut values = std::collections::HashMap::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_section = line == "[Proxy Settings]";
        } else if in_section && let Some((key, value)) = line.split_once('=') {
            let key = key.split('[').next().unwrap_or_default().trim();
            values.insert(key.to_string(), value.trim().to_string());
        }
    }
    let value = |key: &str| values.get(key).cloned().unwrap_or_default();
    match value("ProxyType").as_str() {
        "1" => {
            // KDE can also list the only hosts that do use the proxy. That
            // cannot be expressed here, so then every host uses it.
            let reversed = value("ReversedException") == "true";
            ProxySettings {
                http: Proxy::parse(&value("httpProxy"), "http"),
                https: Proxy::parse(&value("httpsProxy"), "http"),
                socks: Proxy::parse(&value("socksProxy"), "socks5"),
                bypass: if reversed {
                    Vec::new()
                } else {
                    split_hosts(&value("NoProxyFor"))
                },
            }
            .into_system()
        }
        "2" => match value("Proxy Config Script") {
            script if script.is_empty() => SystemProxy::AutoDetect,
            script => SystemProxy::Script(script),
        },
        "3" => SystemProxy::AutoDetect,
        "4" => proxy_from_env(|name| {
            // The entries name the variables to use.
            let entry = match name {
                "http_proxy" => value("httpProxy"),
                "https_proxy" => value("httpsProxy"),
                "all_proxy" => value("socksProxy"),
                "no_proxy" => value("NoProxyFor"),
                _ => String::new(),
            };
            get(if entry.is_empty() { name } else { &entry })
        }),
        _ => SystemProxy::Direct,
    }
}

/// Reads the Internet settings of Windows. `server` is `proxy:3128` for
/// everything, or `http=proxy:3128;socks=proxy:1080`.
pub fn parse_windows_proxy(enabled: bool, server: &str, bypass: &str, script: &str) -> SystemProxy {
    if !script.trim().is_empty() {
        return SystemProxy::Script(script.trim().to_string());
    }
    if !enabled {
        return SystemProxy::Direct;
    }
    let one = |name: &str, scheme: &str| {
        server
            .split(';')
            .find_map(|part| match part.split_once('=') {
                Some((key, address)) => key
                    .trim()
                    .eq_ignore_ascii_case(name)
                    .then(|| Proxy::parse(address, scheme))?,
                None if name == "socks" => None,
                None => Proxy::parse(part, scheme),
            })
    };
    ProxySettings {
        http: one("http", "http"),
        https: one("https", "http"),
        socks: one("socks", "socks5"),
        bypass: split_hosts(&bypass.replace(';', ",")),
    }
    .into_system()
}

/// The environment first, then the desktop's own settings.
pub fn system_proxy() -> SystemProxy {
    let get = |name: &str| std::env::var(name).ok();
    let from_env = proxy_from_env(get);
    if from_env != SystemProxy::Direct {
        return from_env;
    }
    #[cfg(windows)]
    return super::windows::proxy();
    #[cfg(not(windows))]
    match Desktop::current() {
        Desktop::Kde => solene_core::dirs::config()
            .and_then(|dir| std::fs::read_to_string(dir.join("kioslaverc")).ok())
            .map_or(SystemProxy::Direct, |text| parse_kde_proxy(&text, get)),
        desktop if desktop.uses_gnome_settings() => gnome_proxy_query()
            .run()
            .map_or(SystemProxy::Direct, |text| parse_gnome_proxy(&text)),
        _ => SystemProxy::Direct,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    fn manual(proxy: SystemProxy) -> ProxySettings {
        match proxy {
            SystemProxy::Manual(settings) => settings,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn windows() {
        let one = manual(parse_windows_proxy(true, "proxy:3128", "*.lan;<local>", ""));
        assert_eq!(
            one.proxy_for("https", "a.org").unwrap().url(),
            "http://proxy:3128"
        );
        assert!(one.bypasses("nas.lan") && one.bypasses("nas") && one.socks.is_none());
        let each = parse_windows_proxy(true, "http=a:1;socks=c:3", "", "");
        let each = manual(each);
        assert_eq!(each.proxy_for("http", "a.org").unwrap().url(), "http://a:1");
        assert_eq!(
            each.proxy_for("https", "a.org").unwrap().url(),
            "socks5://c:3"
        );
        assert_eq!(
            parse_windows_proxy(false, "a:1", "", ""),
            SystemProxy::Direct
        );
        assert_eq!(
            parse_windows_proxy(false, "", "", "http://a/p.pac"),
            SystemProxy::Script("http://a/p.pac".into())
        );
    }

    #[test]
    fn environment() {
        let env = |name: &str| match name {
            "http_proxy" => Some("http://me:pw@proxy.example:3128/".to_string()),
            "HTTPS_PROXY" => Some("proxy.example:3129".to_string()),
            "all_proxy" => Some("socks5h://[::1]:1080".to_string()),
            "no_proxy" => Some("example.com, 10.0.0.0/8,.lan".to_string()),
            _ => None,
        };
        let settings = manual(proxy_from_env(env));
        assert_eq!(
            settings.proxy_for("http", "a.org").unwrap().url(),
            "http://proxy.example:3128"
        );
        assert_eq!(
            settings.proxy_for("https", "a.org").unwrap().url(),
            "http://proxy.example:3129"
        );
        assert_eq!(
            settings.proxy_for("ftp", "a.org").unwrap().url(),
            "socks5://[::1]:1080"
        );
        for direct in [
            "www.example.com",
            "10.1.2.3",
            "nas.lan",
            "localhost",
            "[::1]",
            "127.0.0.9",
        ] {
            assert_eq!(settings.proxy_for("http", direct), None, "{direct}");
        }
        assert!(!settings.bypasses("badexample.com") && !settings.bypasses("11.0.0.1"));
        assert_eq!(proxy_from_env(|_| None), SystemProxy::Direct);
    }

    #[test]
    fn gnome() {
        let text = "org.gnome.system.proxy autoconfig-url ''\norg.gnome.system.proxy ignore-hosts ['localhost', '192.168.0.0/16']\norg.gnome.system.proxy mode 'manual'\norg.gnome.system.proxy.http host 'p.example'\norg.gnome.system.proxy.http port 8080\norg.gnome.system.proxy.https host ''\norg.gnome.system.proxy.https port 0\n";
        let settings = manual(parse_gnome_proxy(text));
        assert_eq!(
            settings.http.as_ref().unwrap().url(),
            "http://p.example:8080"
        );
        assert_eq!(settings.https, None);
        assert!(settings.bypasses("192.168.3.4"));
        assert_eq!(
            parse_gnome_proxy(&text.replace("manual", "none")),
            SystemProxy::Direct
        );
        assert_eq!(
            parse_gnome_proxy(&text.replace("manual", "auto")),
            SystemProxy::AutoDetect
        );
        let script = "org.gnome.system.proxy autoconfig-url 'http://w.example/p.pac'\norg.gnome.system.proxy mode 'auto'\n";
        assert_eq!(
            parse_gnome_proxy(script),
            SystemProxy::Script("http://w.example/p.pac".into())
        );
    }

    #[test]
    fn kde() {
        let text = "[Other]\nProxyType=2\n[Proxy Settings][$Version]\nx=1\n[Proxy Settings]\nProxyType=1\nhttpProxy=http://p.example 8080\nsocksProxy=socks://s.example:1080\nNoProxyFor=a.example,b.example\n";
        let settings = manual(parse_kde_proxy(text, |_| None));
        assert_eq!(
            settings.http.as_ref().unwrap().url(),
            "http://p.example:8080"
        );
        assert_eq!(
            settings.socks.as_ref().unwrap().url(),
            "socks5://s.example:1080"
        );
        assert!(settings.bypasses("x.b.example"));
        let from_env = "[Proxy Settings]\nProxyType=4\nhttpProxy=MY_PROXY\n";
        let get = |name: &str| (name == "MY_PROXY").then(|| "q.example:1".to_string());
        assert_eq!(
            manual(parse_kde_proxy(from_env, get)).http.unwrap().host,
            "q.example"
        );
        assert_eq!(parse_kde_proxy("", |_| None), SystemProxy::Direct);
    }

    #[test]
    fn junk_is_safe() {
        let parts = [
            "[Proxy Settings]",
            "ProxyType",
            "=",
            "1",
            "\n",
            "httpProxy",
            "://",
            "é",
            "@",
            ":",
            "[",
            " ",
            "org.gnome.system.proxy",
            "mode",
            "'",
        ];
        let mut g = Gen::new(17);
        for _ in 0..5000 {
            let text = g.text(&parts, 14);
            parse_kde_proxy(&text, |_| Some(text.clone()));
            parse_gnome_proxy(&text);
            Proxy::parse(&text, "http");
            let settings = ProxySettings {
                bypass: vec![text.clone()],
                ..ProxySettings::default()
            };
            settings.bypasses(&text);
        }
    }
}
