//! What Windows keeps in its registry.

use super::SystemProxy;
use super::proxy::parse_windows_proxy;
use crate::sun::Zone;
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

/// The name the installer registers for web links, see `dist/windows/solene.nsi`.
const LINK_CLASS: &str = "SoleneHTML";

pub(super) fn is_default() -> Option<bool> {
    let choice = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice";
    let class = CURRENT_USER.open(choice).ok()?.get_string("ProgId").ok()?;
    Some(class == LINK_CLASS)
}

pub(super) fn proxy() -> SystemProxy {
    let path = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";
    let Ok(key) = CURRENT_USER.open(path) else {
        return SystemProxy::Direct;
    };
    let text = |name: &str| key.get_string(name).unwrap_or_default();
    parse_windows_proxy(
        key.get_u32("ProxyEnable").unwrap_or(0) != 0,
        &text("ProxyServer"),
        &text("ProxyOverride"),
        &text("AutoConfigURL"),
    )
}

pub(crate) fn zone() -> Option<Zone> {
    let path = r"SYSTEM\CurrentControlSet\Control\TimeZoneInformation";
    let key = LOCAL_MACHINE.open(path).ok()?;
    // The registry keeps these signed numbers as plain DWORDs.
    let minutes = |name: &str| key.get_u32(name).ok().map(u32::cast_signed);
    let start = |name: &str| key.get_value(name).map(|value| value.to_vec());
    Zone::from_windows(
        minutes("Bias")?,
        minutes("DaylightBias").unwrap_or(-60),
        &start("StandardStart").unwrap_or_default(),
        &start("DaylightStart").unwrap_or_default(),
    )
}
