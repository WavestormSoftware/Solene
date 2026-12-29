//! The proxy every connection goes through.
//!
//! A proxy often hides the user, so a wrong address never means a direct
//! connection: it means no connection, and a word to the user.

use std::time::{Duration, Instant};

use solene_engine::{EngineCommand, ProxyMode, ProxyOptions};
use solene_services::desktop::{SystemProxy, proxy_from_env, system_proxy};

use crate::keyring::{Answer, Attributes, Secret, attributes};
use crate::state::{Notice, State};

/// How often the desktop is asked again.
const LOOK_AGAIN: Duration = Duration::from_secs(120);
/// Pages wait this long for the desktop's answer at the start.
const PATIENCE: Duration = Duration::from_secs(2);
/// Typing an address changes the setting with every key.
const SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 800 });
/// Nobody listens on port 1, so every request fails.
const NOWHERE: &str = "socks5h://127.0.0.1:1";

#[derive(Default)]
pub(super) struct Proxy {
    /// What the desktop said last.
    system: Option<ProxyOptions>,
    asked: Option<Instant>,
    sent: Option<ProxyOptions>,
    changed: Option<(ProxyOptions, Instant)>,
    /// For which account the password was looked up, and what came of it.
    password: Option<(Attributes, Option<Secret>)>,
}

/// The user's own proxy address, with a port, or what is wrong with it.
pub(super) fn address(typed: &str) -> Result<String, &'static str> {
    let typed = typed.trim().trim_end_matches('/');
    let Some((scheme, server)) = typed.split_once("://") else {
        return Err(
            "Your proxy address has to start with http://, https://, socks5:// or socks5h://.",
        );
    };
    let scheme = scheme.to_ascii_lowercase();
    let port = match scheme.as_str() {
        "http" => 80,
        "https" => 443,
        "socks5" | "socks5h" => 1080,
        _ => return Err("Solene knows http, https, socks5 and socks5h proxies."),
    };
    if server.contains('@') {
        return Err("Put the user name of your proxy in its own field, not in the address.");
    }
    let wrong = "Your proxy address isn't complete.";
    if server.is_empty()
        || server.contains(|c: char| c.is_whitespace() || c.is_control() || "/?#\\".contains(c))
    {
        return Err(wrong);
    }
    let after_brackets = server.rfind(']').map_or(0, |at| at + 1);
    match server[after_brackets..].split_once(':') {
        None => Ok(format!("{scheme}://{server}:{port}")),
        Some((_, port)) if port.parse::<u16>().is_ok_and(|port| port > 0) => {
            let host_is_empty = server.starts_with(':');
            (!host_is_empty)
                .then(|| format!("{scheme}://{server}"))
                .ok_or(wrong)
        }
        Some(_) => Err(wrong),
    }
}

fn from_system(system: SystemProxy) -> ProxyOptions {
    match system {
        SystemProxy::Direct => ProxyOptions {
            mode: ProxyMode::None,
            ..ProxyOptions::default()
        },
        // The engine takes one proxy. Nearly every page is https.
        SystemProxy::Manual(settings) => {
            let proxy = settings.https.or(settings.socks).or(settings.http);
            ProxyOptions {
                mode: ProxyMode::Manual,
                url: proxy.map(|proxy| proxy.url()).unwrap_or_default(),
                bypass: settings.bypass,
                ..ProxyOptions::default()
            }
        }
        SystemProxy::Script(url) => ProxyOptions {
            mode: ProxyMode::Script,
            url,
            ..ProxyOptions::default()
        },
        SystemProxy::AutoDetect => ProxyOptions {
            mode: ProxyMode::Script,
            url: "http://wpad/wpad.dat".into(),
            ..ProxyOptions::default()
        },
    }
}

/// Asks the desktop. Runs a program on some, so never on the UI thread.
fn look() -> ProxyOptions {
    if cfg!(test) {
        return from_system(SystemProxy::Direct);
    }
    // The engine reads the environment itself, with a proxy for each scheme
    // and the password that can be in it.
    if proxy_from_env(|name| std::env::var(name).ok()) != SystemProxy::Direct {
        return ProxyOptions::default();
    }
    from_system(system_proxy())
}

fn own_proxy_is_used(s: &State) -> bool {
    match s.config.text("network.proxy").as_str() {
        "manual" => true,
        "private" => s.private_window,
        _ => false,
    }
}

/// `None` while the desktop hasn't answered yet.
fn wanted(s: &State) -> Option<ProxyOptions> {
    if own_proxy_is_used(s) {
        let user = s.config.text("network.proxy_user").trim().to_string();
        return Some(ProxyOptions {
            mode: ProxyMode::Manual,
            url: address(&s.config.text("network.proxy_url")).unwrap_or(NOWHERE.into()),
            password: match &s.parts.privacy.shared.borrow().proxy.password {
                Some((account, Some(password)))
                    if !user.is_empty() && *account == self::account(s) =>
                {
                    password.expose().to_string()
                }
                _ => String::new(),
            },
            username: user,
            bypass: s
                .config
                .list("network.proxy_bypass")
                .iter()
                .map(|host| host.trim().to_string())
                .filter(|host| !host.is_empty())
                .collect(),
        });
    }
    if s.config.text("network.proxy") == "system" {
        return s.parts.privacy.shared.borrow().proxy.system.clone();
    }
    Some(from_system(SystemProxy::Direct))
}

/// The address is part of it, so a password never goes to another proxy.
fn account(s: &State) -> Attributes {
    let server = s.config.text("network.proxy_url");
    let user = s.config.text("network.proxy_user");
    attributes(&[
        ("type", "proxy"),
        ("server", server.trim().trim_end_matches('/')),
        ("user", user.trim()),
    ])
}

/// Whether pages can load without going around the proxy.
pub(super) fn is_ready(s: &State) -> bool {
    s.parts.privacy.shared.borrow().proxy.sent.is_some()
}

pub(super) fn sync(s: &mut State) {
    let now = Instant::now();
    look_at_system(s, now);
    look_up_password(s);
    let Some(wanted) = wanted(s) else { return };
    {
        let proxy = &mut s.parts.privacy.shared.borrow_mut().proxy;
        if proxy.sent.as_ref() == Some(&wanted) {
            proxy.changed = None;
            return;
        }
        if proxy.sent.is_some() {
            let since = match &proxy.changed {
                Some((options, since)) if *options == wanted => *since,
                _ => now,
            };
            proxy.changed = Some((wanted.clone(), since));
            if now.duration_since(since) < SETTLE {
                return;
            }
        }
        proxy.changed = None;
        proxy.sent = Some(wanted.clone());
    }
    // Nothing filled in yet is no mistake.
    let typed = s.config.text("network.proxy_url");
    if own_proxy_is_used(s) && !typed.is_empty() && address(&typed).is_err() {
        s.notify(Notice::new("Pages can't load: check your proxy address."));
    }
    let mode = wanted.mode;
    s.request(
        |request_id| EngineCommand::SetProxy {
            request_id,
            proxy: wanted,
        },
        move |s, result| {
            // The engine's words can hold the address with the password.
            if result.is_err() {
                match mode {
                    ProxyMode::Script => s.notify(Notice::new(
                        "Solene can't use the proxy script of this computer.",
                    )),
                    ProxyMode::Manual => s.notify(Notice::new(
                        "Your proxy isn't used yet. Pages may load without it.",
                    )),
                    _ => {}
                }
            }
        },
    );
}

fn look_at_system(s: &mut State, now: Instant) {
    if s.config.text("network.proxy") != "system" {
        return;
    }
    let mut shared = s.parts.privacy.shared.borrow_mut();
    let proxy = &mut shared.proxy;
    if let Some(asked) = proxy.asked {
        let waited = now.duration_since(asked);
        if proxy.system.is_none() && waited > PATIENCE {
            proxy.system = Some(ProxyOptions::default());
        }
        if waited < LOOK_AGAIN {
            return;
        }
    }
    proxy.asked = Some(now);
    drop(shared);
    s.background(look, |s, found| {
        s.parts.privacy.shared.borrow_mut().proxy.system = Some(found);
    });
}

fn look_up_password(s: &mut State) {
    if !own_proxy_is_used(s) || s.config.text("network.proxy_user").trim().is_empty() {
        return;
    }
    let account = account(s);
    {
        let password = &mut s.parts.privacy.shared.borrow_mut().proxy.password;
        if password.as_ref().is_some_and(|known| known.0 == account) {
            return;
        }
        *password = Some((account.clone(), None));
    }
    let asked = account.clone();
    s.with_keyring(
        move |keyring| keyring.get(&asked),
        move |s, answer| match answer {
            Ok(found) => {
                let password = &mut s.parts.privacy.shared.borrow_mut().proxy.password;
                // The user can have typed one, or another account, by now.
                if let Some((known, slot @ None)) = password
                    && *known == account
                {
                    *slot = found;
                }
            }
            Err(error) => s.notify(Notice::new(format!("No proxy password. {error}"))),
        },
    );
}

/// Use this password for the proxy in the settings and keep it in the keyring.
/// Without a keyring it lasts until Solene closes, and the user is told so.
#[allow(unused)]
pub(crate) fn set_proxy_password(s: &mut State, password: String) {
    let account = account(s);
    let secret = (!password.is_empty()).then(|| Secret::new(password));
    s.parts.privacy.shared.borrow_mut().proxy.password = Some((account.clone(), secret.clone()));
    let keeps = secret.is_some();
    s.with_keyring(
        move |keyring| match secret {
            Some(secret) => keyring.set("Solene proxy password", &account, &secret),
            None => keyring.delete(&account).map(|_| ()),
        },
        move |s, answer| {
            if let Err(error) = answer {
                s.notify(Notice::new(if keeps {
                    format!("Kept until you close Solene. {error}")
                } else {
                    format!("The password is still saved. {error}")
                }));
            }
        },
    );
}

pub(super) fn has_password(s: &State) -> bool {
    let account = account(s);
    let password = &s.parts.privacy.shared.borrow().proxy.password;
    matches!(password, Some((known, Some(_))) if *known == account)
}

/// The password for the proxy in the settings.
#[allow(unused)]
pub(crate) fn proxy_password(
    s: &mut State,
    then: impl FnOnce(&mut State, Answer<Option<Secret>>) + 'static,
) {
    let account = account(s);
    let known = match &s.parts.privacy.shared.borrow().proxy.password {
        Some((known, Some(password))) if *known == account => Some(password.clone()),
        _ => None,
    };
    match known {
        Some(password) => then(s, Ok(Some(password))),
        None => s.with_keyring(move |keyring| keyring.get(&account), then),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solene_services::desktop::parse_gnome_proxy;

    #[test]
    fn addresses_are_complete_or_refused() {
        for (typed, full) in [
            ("socks5h://127.0.0.1:9050/", "socks5h://127.0.0.1:9050"),
            ("HTTP://proxy.example", "http://proxy.example:80"),
            ("socks5://[::1]", "socks5://[::1]:1080"),
            ("https://[::1]:8443", "https://[::1]:8443"),
        ] {
            assert_eq!(address(typed).as_deref(), Ok(full));
        }
        for bad in [
            "",
            "proxy:80",
            "ftp://proxy",
            "http://me:secret@proxy:80",
            "http://:80",
            "http://proxy:0",
            "http://proxy:99999",
            "http://proxy/path",
        ] {
            let error = address(bad).unwrap_err();
            assert!(!error.contains("secret"), "{bad}");
        }
    }

    #[test]
    fn desktop_settings_become_one_proxy() {
        let text = "org.gnome.system.proxy mode 'manual'\n\
                    org.gnome.system.proxy ignore-hosts ['localhost', '10.0.0.0/8']\n\
                    org.gnome.system.proxy.http host 'plain.example'\n\
                    org.gnome.system.proxy.http port 8080\n\
                    org.gnome.system.proxy.https host 'safe.example'\n\
                    org.gnome.system.proxy.https port 8443\n";
        let options = from_system(parse_gnome_proxy(text));
        assert_eq!(options.mode, ProxyMode::Manual);
        assert_eq!(options.url, "http://safe.example:8443");
        assert_eq!(options.bypass, ["localhost", "10.0.0.0/8"]);
        assert_eq!(from_system(SystemProxy::Direct).mode, ProxyMode::None);
        let script = SystemProxy::Script("http://w.example/p.pac".into());
        assert_eq!(from_system(script).mode, ProxyMode::Script);
    }
}
