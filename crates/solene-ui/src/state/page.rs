//! What the engine tells about the page in each view, besides its address.

use super::*;
use rune::Pixels;
use solene_engine::{BlockedHost, DateRequest, Indicators, LoginField, MediaInfo, SelectRequest};

/// Kept as long as the view lives.
#[derive(Default)]
pub(crate) struct PageInfo {
    /// Also right while one of Solene's pages is in front.
    pub(crate) load: Option<LoadState>,
    pub(crate) icon: Option<Pixels>,
    /// The color that stands out in the icon.
    pub(crate) icon_color: Option<u32>,
    pub(crate) indicators: Indicators,
    pub(crate) media: Option<MediaInfo>,
    pub(crate) hovered_link: Option<String>,
    pub(crate) tooltip: Option<String>,
    pub(crate) theme_color: Option<u32>,
    pub(crate) blocked: u64,
    pub(crate) blocked_hosts: Vec<BlockedHost>,
    pub(crate) fullscreen: bool,
    pub(crate) picker: Option<Picker>,
    pub(crate) login_field: Option<LoginField>,
}

/// A control that the page asks the browser to draw.
pub(crate) enum Picker {
    Select(SelectRequest),
    Color,
    Date(DateRequest),
}

impl State {
    pub(crate) fn page(&self, view: ViewId) -> Option<&PageInfo> {
        self.pages.get(&view)
    }

    pub(crate) fn page_mut(&mut self, view: ViewId) -> &mut PageInfo {
        self.pages.entry(view).or_default()
    }

    /// The page in front, when the active tab shows one.
    pub(crate) fn active_page(&self) -> Option<&PageInfo> {
        self.page(self.active_view()?)
    }

    pub(crate) fn is_page_fullscreen(&self) -> bool {
        self.active_page().is_some_and(|page| page.fullscreen)
    }

    pub(super) fn on_page_event(&mut self, event: EngineEvent) -> bool {
        match event {
            EngineEvent::FaviconChanged { view_id, png } => self.on_favicon(view_id, png),
            EngineEvent::IndicatorsChanged {
                view_id,
                indicators,
            } => {
                if let Some(tab) = self.tab_for_view(view_id)
                    && let Some(tab) = self.browser.tab_mut(tab)
                {
                    tab.muted = indicators.muted;
                }
                let page = self.page_mut(view_id);
                let changed = page.indicators != indicators;
                page.indicators = indicators;
                changed
            }
            EngineEvent::MediaChanged(media) => {
                let view = media.view_id;
                self.page_mut(view).media = (!media.title.is_empty()).then_some(media);
                true
            }
            EngineEvent::LinkHovered { view_id, url } => {
                self.page_mut(view_id).hovered_link = url;
                self.visible_views().contains(&view_id)
            }
            EngineEvent::TooltipChanged { view_id, text } => {
                self.page_mut(view_id).tooltip = text;
                self.visible_views().contains(&view_id)
            }
            EngineEvent::ThemeColorChanged { view_id, color } => {
                self.page_mut(view_id).theme_color = color;
                self.active_view() == Some(view_id)
            }
            EngineEvent::FullscreenChanged {
                view_id,
                fullscreen,
            } => {
                self.page_mut(view_id).fullscreen = fullscreen;
                self.sync_view_state();
                if fullscreen && self.active_view() != Some(view_id) {
                    // Only the page in front may take the screen.
                    self.refuse_fullscreen(view_id);
                }
                true
            }
            EngineEvent::SelectRequested(request) => {
                let view = request.view_id;
                self.page_mut(view).picker = Some(Picker::Select(request));
                true
            }
            EngineEvent::ColorRequested { view_id, .. } => {
                self.page_mut(view_id).picker = Some(Picker::Color);
                true
            }
            EngineEvent::DateRequested(request) => {
                let view = request.view_id;
                self.page_mut(view).picker = Some(Picker::Date(request));
                true
            }
            EngineEvent::PickerClosed { view_id } => self.page_mut(view_id).picker.take().is_some(),
            EngineEvent::PageBlockedChanged {
                view_id,
                total,
                hosts,
            } => {
                let page = self.page_mut(view_id);
                page.blocked = total;
                page.blocked_hosts = hosts;
                self.active_view() == Some(view_id)
            }
            EngineEvent::RequestsBlocked { count, private } => {
                // Every window hears this, and it counts once.
                if !private && self.parts.privacy.leads() {
                    self.store.stats().add_blocked("", count);
                }
                false
            }
            EngineEvent::LoginFieldFocused(field) => {
                let view = field.view_id;
                self.page_mut(view).login_field = Some(field);
                true
            }
            EngineEvent::LoginFieldBlurred { view_id } => {
                self.page_mut(view_id).login_field.take().is_some()
            }
            _ => false,
        }
    }

    fn on_favicon(&mut self, view_id: ViewId, png: Vec<u8>) -> bool {
        let url = self
            .tab_for_view(view_id)
            .and_then(|tab| self.browser.tab(tab))
            .filter(|tab| !tab.private)
            .and_then(|tab| tab.trail.page().map(|(url, _)| url.to_string()));
        let icon = decode_icon(&png);
        if let Some(url) = url
            && icon.is_some()
        {
            self.store.icons().put(&url, png);
            self.icons.borrow_mut().remove(&host_of_url(&url));
        }
        let page = self.page_mut(view_id);
        let (icon, color) = icon.unzip();
        page.icon = icon;
        page.icon_color = color.flatten();
        true
    }

    /// Icons show where someone was, so they go with the history.
    pub(crate) fn forget_icons(&mut self) {
        self.icons.borrow_mut().clear();
        self.parts.page.forget_colors();
    }

    /// The icon of a site from an earlier visit.
    pub(crate) fn site_icon(&self, url: &str) -> Option<Pixels> {
        let host = host_of_url(url);
        if host.is_empty() {
            return None;
        }
        self.icons
            .borrow_mut()
            .entry(host.clone())
            .or_insert_with(|| {
                self.store
                    .icons()
                    .get(&host)
                    .and_then(|png| decode_icon(&png))
                    .map(|(icon, _)| icon)
            })
            .clone()
    }

    /// The icon in front of a tab.
    pub(crate) fn tab_icon(&self, tab: &TabState) -> Option<Pixels> {
        if !tab.trail.shows_web() {
            return None;
        }
        tab.view
            .and_then(|view| self.page(view))
            .and_then(|page| page.icon.clone())
            .or_else(|| self.site_icon(&tab.url))
    }

    pub(crate) fn set_tab_muted(&mut self, id: TabId, muted: bool) {
        let Some(tab) = self.browser.tab_mut(id) else {
            return;
        };
        tab.muted = muted;
        if let Some(view_id) = tab.view {
            self.page_mut(view_id).indicators.muted = muted;
            self.tell(|request_id| EngineCommand::SetMuted {
                request_id,
                view_id,
                muted,
            });
        }
    }
}

/// Larger than any favicon; keeps a hostile page from filling the memory.
const MAX_ICON_BYTES: usize = 256 * 1024;

/// The icon, and the color that stands out in it.
fn decode_icon(png: &[u8]) -> Option<(Pixels, Option<u32>)> {
    if png.is_empty() || png.len() > MAX_ICON_BYTES {
        return None;
    }
    let limits = rune::ImageLimits::default();
    let (width, height, rgba) = rune::raster_rgba_contain(png, 64, 64, limits).ok()?;
    let color = crate::parts::page::colors::vivid(&rgba);
    Some((Pixels::from_rgba(width, height, rgba), color))
}
