//! The calendar and the clock for date and time fields.

use rune::{Color, El, Key, KeyEvent, ScrollSpec, Tx, col, row};
use solene_engine::{DateInputKind as Kind, DateRequest};

use super::calendar::{
    DAYS, Date, MONTHS, Minutes, allowed, format, now, parse, system_locale, week_start,
};
use super::picker::{self, Answer, KEY, Open as Picker};
use crate::icons;
use crate::shell::{on, on_key};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, Tone, sp};

const CELL: f32 = 36.0;
const CELL_H: f32 = 32.0;
/// Of the whole panel at its tallest.
pub(super) const HEIGHT: f32 = 316.0;
const WEEKS: f32 = 34.0;

/// What one step in the grid is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Level {
    Days,
    Months,
    Years,
}

pub(super) struct Open {
    kind: Kind,
    min: String,
    max: String,
    /// What the field holds.
    chosen: Option<Date>,
    /// Where you are. The page in view is the one with this day.
    date: Date,
    time: Minutes,
    level: Level,
    today: Date,
    week_start: u32,
}

impl Open {
    pub(super) fn new(request: &DateRequest) -> Self {
        let (today, minute) = now();
        let value = parse(request.kind, &request.value);
        let mut open = Self {
            kind: request.kind,
            min: request.min.clone(),
            max: request.max.clone(),
            chosen: value.date,
            date: value.date.unwrap_or(today),
            time: value.time.unwrap_or(minute),
            level: if request.kind == Kind::Month {
                Level::Months
            } else {
                Level::Days
            },
            today,
            week_start: week_start(&system_locale()),
        };
        // An empty field with limits opens where a choice is possible.
        if value.date.is_none() && !open.fits(open.date, open.time) {
            let limit = [&open.min, &open.max].map(|limit| parse(open.kind, limit));
            let start = limit
                .into_iter()
                .find(|limit| limit.date.unwrap_or(today) != today || limit.time.is_some());
            if let Some(start) = start {
                open.date = start.date.unwrap_or(open.date);
                open.time = start.time.unwrap_or(open.time);
            }
        }
        open
    }

    fn fits(&self, date: Date, time: Minutes) -> bool {
        allowed(self.kind, date, time, &self.min, &self.max)
    }

    /// Any minute of this day will do for a field with a time.
    fn day_fits(&self, date: Date) -> bool {
        match self.kind {
            Kind::DateTime => {
                let day = |text: &str| text.split(['T', ' ']).next().unwrap_or("").to_string();
                allowed(Kind::Date, date, 0, &day(&self.min), &day(&self.max))
            }
            _ => self.fits(date, 0),
        }
    }

    fn base(&self) -> Level {
        match self.kind {
            Kind::Month => Level::Months,
            _ => Level::Days,
        }
    }

    fn has_date(&self) -> bool {
        self.kind != Kind::Time
    }

    fn has_time(&self) -> bool {
        matches!(self.kind, Kind::Time | Kind::DateTime)
    }

    fn moved(&self, by: i32) -> Date {
        match self.level {
            Level::Days => self.date.plus_days(i64::from(by)),
            Level::Months => self.date.plus_months(by),
            Level::Years => self.date.plus_months(by * 12),
        }
    }

    /// The page before or after.
    fn turned(&self, by: i32) -> Date {
        self.date.plus_months(match self.level {
            Level::Days => by,
            Level::Months => by * 12,
            Level::Years => by * 144,
        })
    }

    pub(super) fn reveal(&self, tx: &mut Tx) {
        if self.has_time() {
            tx.scroll_center_in_instant("time-hour", format!("hour-{}", self.time / 60));
            tx.scroll_center_in_instant("time-minute", format!("minute-{}", self.time % 60));
        }
    }

    pub(super) fn view(&self, t: &ThemeTokens, _request: &DateRequest) -> El {
        let mut both = row().gap(sp(t, 12.0));
        if self.has_date() {
            both = both.child(self.calendar(t));
        }
        if self.has_time() {
            both = both.child(self.clock(t));
        }
        let mut foot = row()
            .w_full()
            .gap(sp(t, 4.0))
            .child(ui::button(
                t,
                "date-clear",
                "Clear",
                Tone::Quiet,
                |s, tx| {
                    picker::answer(s, Answer::Date(Some(String::new())), tx);
                },
            ))
            .child(ui::grow());
        let name = match self.kind {
            Kind::Date => "Today",
            Kind::Month => "This month",
            Kind::Week => "This week",
            Kind::Time | Kind::DateTime => "Now",
        };
        let (today, minute) = now();
        foot = foot.child(ui::button_if(
            t,
            "date-today",
            name,
            Tone::Quiet,
            self.fits(today, minute),
            move |s, tx| {
                with(s, |open| (open.date, open.time) = (today, minute));
                finish(s, tx);
            },
        ));
        if self.has_time() {
            foot = foot.child(ui::button_if(
                t,
                "date-done",
                "Set",
                Tone::Primary,
                self.fits(self.date, self.time),
                finish,
            ));
        }
        col()
            .role("dialog")
            .label(if self.has_date() {
                "Choose a date"
            } else {
                "Choose a time"
            })
            .padding(sp(t, 12.0))
            .gap(sp(t, 8.0))
            .child(both)
            .child(foot)
    }

    fn title(&self) -> String {
        match self.level {
            Level::Days => format!(
                "{} {}",
                MONTHS[self.date.month as usize - 1],
                self.date.year
            ),
            Level::Months => self.date.year.to_string(),
            Level::Years => {
                let first = first_year(self.date.year);
                format!("{first} – {}", (first + 11).min(9999))
            }
        }
    }

    fn calendar(&self, t: &ThemeTokens) -> El {
        let title = self.title();
        let up = self.level != Level::Years;
        let heading = row()
            .key("date-title")
            .role("button")
            .label(title.clone())
            .h(ui::SMALL_CONTROL)
            .px(sp(t, 8.0))
            .gap(sp(t, 4.0))
            .center_y()
            .on_press(on(|s: &mut State, _: &mut Tx| {
                with(s, |open| {
                    open.level = match open.level {
                        Level::Days => Level::Months,
                        _ => Level::Years,
                    };
                });
            }));
        let mut heading = if up {
            ui::pressable(
                t,
                ui::rounded(t, heading, t.radius_button * 0.8),
                Color::TRANSPARENT,
                true,
            )
        } else {
            heading
        };
        heading =
            heading.child(ui::number(t, title, ui::size::BODY, ui::STRONG, t.text).a11y_hidden());
        if up {
            heading = heading.child(ui::glyph(&icons::CHEVRON_DOWN, 12.0, t.text_muted));
        }
        let turn = |key: &str, name: &str, icon, by: i32| {
            IconButton::new(key, name, icon)
                .small()
                .build(t, move |s, _| {
                    with(s, |open| open.date = open.turned(by));
                })
        };
        let head = row()
            .w_full()
            .center_y()
            .child(heading)
            .child(ui::grow())
            .child(turn("date-back", "Earlier", &icons::CHEVRON_LEFT, -1))
            .child(turn("date-next", "Later", &icons::CHEVRON_RIGHT, 1));
        let grid = match self.level {
            Level::Days => self.days(t),
            Level::Months => self.months(t),
            Level::Years => self.years(t),
        };
        let weeks = if self.kind == Kind::Week { WEEKS } else { 0.0 };
        let grid = col()
            .child(grid.key(format!("date-{:?}", self.level)))
            .key(KEY)
            .role("grid")
            .label(self.title())
            .focusable(true)
            .no_focus_ring()
            .on_key(on_key(key))
            .active_descendant(self.cell_key(self.date));
        col()
            .w(CELL * 7.0 + weeks)
            .gap(sp(t, 6.0))
            .child(head)
            .child(grid)
    }

    fn cell_key(&self, date: Date) -> String {
        match self.level {
            Level::Days => format!("day-{}", date.text()),
            Level::Months => format!("month-{}-{}", date.year, date.month),
            Level::Years => format!("year-{}", date.year),
        }
    }

    fn cell(&self, t: &ThemeTokens, date: Date, look: Look) -> El {
        let ink = if look.chosen {
            t.accent_text
        } else if look.faint {
            t.text_muted
        } else {
            t.text
        };
        let weekly = self.kind == Kind::Week && self.level == Level::Days;
        let fill = if look.chosen && !weekly {
            t.accent
        } else {
            Color::TRANSPARENT
        };
        let base = row()
            .key(self.cell_key(date))
            .role("gridcell")
            .label(look.label)
            .checked(look.chosen)
            .size(look.width, CELL_H)
            .center()
            .fill(fill)
            .child(ui::number(
                t,
                look.text,
                ui::size::BODY,
                if look.today { ui::STRONG } else { ui::MEDIUM },
                if look.today && !look.chosen {
                    t.accent
                } else {
                    ink
                },
            ));
        let mut base = ui::rounded(t, base, ui::item_radius(t));
        if look.at && !look.chosen && !weekly {
            base = base.border(1.5, t.accent);
        }
        if !look.enabled {
            return base.disabled(true).opacity(0.3);
        }
        if !look.chosen {
            base = base.hover(t.control_hover).press(t.control_pressed);
        }
        base.on_press(on(move |s: &mut State, tx: &mut Tx| {
            with(s, |open| open.date = date);
            choose(s, tx);
        }))
    }

    fn days(&self, t: &ThemeTokens) -> El {
        let start = self.date.page_start(self.week_start);
        let weekly = self.kind == Kind::Week;
        let mut head = row().w_full();
        if weekly {
            head = head.child(small(t, "Week", WEEKS));
        }
        for n in 0..7 {
            let name = DAYS[((self.week_start + n) % 7) as usize];
            head = head.child(small(t, &name[..2], CELL));
        }
        let mut grid = col().w_full().child(head);
        for line in 0..6 {
            let first = start.plus_days(line * 7);
            let mut week = row().w_full().center_y();
            if weekly {
                // The Thursday decides which week it is.
                let (_, number) = first
                    .plus_days(i64::from((10 - self.week_start) % 7))
                    .week();
                week = week.child(small(t, &number.to_string(), WEEKS));
            }
            // A week is chosen as one bar.
            let bar = |other: Date| weekly && other.week() == first.plus_days(3).week();
            let mut cells = row();
            if self.chosen.is_some_and(bar) {
                cells = ui::rounded(t, cells.fill(t.accent), ui::item_radius(t));
            } else if bar(self.date) {
                cells = ui::rounded(t, cells.border(1.5, t.accent), ui::item_radius(t));
            }
            for n in 0..7 {
                let day = first.plus_days(n);
                let same = |other: Date| {
                    if weekly {
                        other.week() == day.week()
                    } else {
                        other == day
                    }
                };
                let label = format!(
                    "{} {} {} {}",
                    DAYS[day.weekday() as usize],
                    day.day,
                    MONTHS[day.month as usize - 1],
                    day.year
                );
                cells = cells.child(self.cell(
                    t,
                    day,
                    Look {
                        text: day.day.to_string(),
                        label,
                        width: CELL,
                        chosen: self.chosen.is_some_and(same),
                        at: same(self.date),
                        today: day == self.today,
                        faint: day.month != self.date.month,
                        enabled: self.day_fits(day),
                    },
                ));
            }
            grid = grid.child(week.child(cells));
        }
        grid
    }

    /// Twelve cells in four rows of three.
    fn twelve(&self, t: &ThemeTokens, look: impl Fn(i32) -> Option<(Date, Look)>) -> El {
        let mut grid = col().w_full().gap(sp(t, 4.0)).py(sp(t, 4.0));
        for line in 0..4 {
            let mut cells = row().w_full().gap(sp(t, 4.0));
            for n in 0..3 {
                if let Some((date, look)) = look(line * 3 + n) {
                    cells = cells.child(self.cell(t, date, look));
                }
            }
            grid = grid.child(cells);
        }
        grid
    }

    fn months(&self, t: &ThemeTokens) -> El {
        let is_month =
            |date: Date, n: i32| date.year == self.date.year && date.month == n as u32 + 1;
        self.twelve(t, |n| {
            let date = Date::new(self.date.year, n as u32 + 1, 1)?;
            let name = MONTHS[n as usize];
            // Another kind of field picks a day later; any may be open.
            let enabled = self.kind != Kind::Month || self.fits(date, 0);
            Some((
                Date {
                    day: self
                        .date
                        .day
                        .min(super::calendar::days_in(date.year, date.month)),
                    ..date
                },
                Look {
                    text: name[..3].to_string(),
                    label: format!("{name} {}", date.year),
                    width: CELL * 7.0 / 3.0 - 3.0,
                    chosen: self.chosen.is_some_and(|chosen| is_month(chosen, n)),
                    at: is_month(self.date, n),
                    today: is_month(self.today, n),
                    faint: false,
                    enabled,
                },
            ))
        })
    }

    fn years(&self, t: &ThemeTokens) -> El {
        let first = first_year(self.date.year);
        self.twelve(t, |n| {
            let year = first + n;
            let date = Date::new(year, self.date.month, 1)?;
            Some((
                Date {
                    day: self
                        .date
                        .day
                        .min(super::calendar::days_in(year, date.month)),
                    ..date
                },
                Look {
                    text: year.to_string(),
                    label: year.to_string(),
                    width: CELL * 7.0 / 3.0 - 3.0,
                    chosen: self.chosen.is_some_and(|chosen| chosen.year == year),
                    at: self.date.year == year,
                    today: self.today.year == year,
                    faint: false,
                    enabled: true,
                },
            ))
        })
    }

    fn clock(&self, t: &ThemeTokens) -> El {
        let hour = self.time / 60;
        let hours = (0..24).map(|n| {
            let any = (0..60).any(|minute| self.fits(self.date, n * 60 + minute));
            (n, any)
        });
        let minutes = (0..60).map(|n| (n, self.fits(self.date, hour * 60 + n)));
        let first = if self.has_date() { "time-hour" } else { KEY };
        let width = if self.has_date() { 44.0 } else { 88.0 };
        row()
            .gap(sp(t, 4.0))
            .child(column(
                t,
                "Hour",
                "time-hour",
                first,
                "hour",
                hour,
                hours,
                width,
            ))
            .child(column(
                t,
                "Minute",
                "time-minute",
                "time-minute",
                "minute",
                self.time % 60,
                minutes,
                width,
            ))
    }
}

struct Look {
    text: String,
    label: String,
    width: f32,
    chosen: bool,
    at: bool,
    today: bool,
    faint: bool,
    enabled: bool,
}

fn first_year(year: i32) -> i32 {
    (year - 1).div_euclid(12) * 12 + 1
}

fn small(t: &ThemeTokens, text: &str, width: f32) -> El {
    row()
        .size(width, 24.0)
        .center()
        .child(ui::number(
            t,
            text,
            ui::size::TINY,
            ui::MEDIUM,
            t.text_muted,
        ))
        .a11y_hidden()
}

/// Hours or minutes, as a list that keeps the chosen one in view.
#[allow(clippy::too_many_arguments)]
fn column(
    t: &ThemeTokens,
    name: &str,
    scope: &'static str,
    focus: &'static str,
    unit: &'static str,
    at: u32,
    values: impl Iterator<Item = (u32, bool)>,
    width: f32,
) -> El {
    let is_hour = unit == "hour";
    let cells = values.map(|(value, enabled)| {
        let chosen = value == at;
        let base = row()
            .key(format!("{unit}-{value}"))
            .role("option")
            .label(format!("{value:02}"))
            .checked(chosen)
            .size(width, 28.0)
            .center()
            .fill(if chosen { t.accent } else { Color::TRANSPARENT })
            .child(ui::number(
                t,
                format!("{value:02}"),
                ui::size::BODY,
                ui::MEDIUM,
                if chosen { t.accent_text } else { t.text },
            ));
        let base = ui::rounded(t, base, ui::item_radius(t));
        if !enabled {
            return base.disabled(true).opacity(0.3);
        }
        let base = if chosen {
            base
        } else {
            base.hover(t.control_hover)
        };
        base.on_press(on(move |s: &mut State, _: &mut Tx| {
            with(s, |open| open.set(is_hour, value));
        }))
    });
    let list = col()
        .key(format!("{scope}-scroll"))
        .h(224.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(20.0)
        .children(cells);
    let list = col()
        .key(focus)
        .role("listbox")
        .label(name)
        .active_descendant(format!("{unit}-{at}"))
        .focusable(true)
        .on_key(on_key(
            move |s: &mut State, event: &KeyEvent, tx: &mut Tx| column_key(s, event, is_hour, tx),
        ))
        .child(list);
    col()
        .key(scope)
        .gap(sp(t, 4.0))
        .child(small(t, name, width).h(ui::SMALL_CONTROL))
        .child(list)
}

impl Open {
    fn set(&mut self, is_hour: bool, value: u32) {
        self.time = if is_hour {
            value % 24 * 60 + self.time % 60
        } else {
            self.time / 60 * 60 + value % 60
        };
    }
}

fn with(s: &mut State, f: impl FnOnce(&mut Open)) {
    if let Some((_, Picker::Date(open))) = picker::open_mut(s) {
        f(open);
    }
}

/// A press or Enter in the grid.
fn choose(s: &mut State, tx: &mut Tx) {
    let mut done = false;
    with(s, |open| {
        if open.level != open.base() {
            open.level = match open.level {
                Level::Years => Level::Months,
                _ => Level::Days,
            };
        } else if open.has_time() {
            open.chosen = Some(open.date);
        } else {
            done = true;
        }
    });
    if done {
        finish(s, tx);
    }
}

fn finish(s: &mut State, tx: &mut Tx) {
    let mut value = None;
    with(s, |open| {
        if open.fits(open.date, open.time) {
            value = Some(format(open.kind, open.date, open.time));
        }
    });
    if value.is_some() {
        picker::answer(s, Answer::Date(value), tx);
    }
}

fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let shift = event.mods.shift;
    let mut enter = false;
    let mut used = true;
    with(s, |open| {
        let line = if open.level == Level::Days { 7 } else { 3 };
        let sideways = if open.kind == Kind::Week && open.level == Level::Days {
            7
        } else {
            1
        };
        open.date = match event.key {
            Key::Left => open.moved(-sideways),
            Key::Right => open.moved(sideways),
            Key::Up => open.moved(-line),
            Key::Down => open.moved(line),
            Key::PageUp if shift => open.date.plus_months(-12),
            Key::PageDown if shift => open.date.plus_months(12),
            Key::PageUp => open.turned(-1),
            Key::PageDown => open.turned(1),
            Key::Home => Date {
                day: 1,
                ..open.date
            },
            Key::End => {
                let day = super::calendar::days_in(open.date.year, open.date.month);
                Date { day, ..open.date }
            }
            Key::Enter => {
                enter = true;
                open.date
            }
            Key::Text(ref text) if text == " " => {
                enter = true;
                open.date
            }
            _ => {
                used = false;
                open.date
            }
        };
        // A day that the field refuses can be passed, not chosen.
        enter &= open.level != open.base() || open.day_fits(open.date);
    });
    if enter {
        choose(s, tx);
    }
    used
}

fn column_key(s: &mut State, event: &KeyEvent, is_hour: bool, tx: &mut Tx) -> bool {
    let count = if is_hour { 24 } else { 60 };
    let mut at = 0;
    with(s, |open| {
        at = if is_hour {
            open.time / 60
        } else {
            open.time % 60
        };
    });
    let next = match &event.key {
        Key::Up => at + count - 1,
        Key::Down => at + 1,
        Key::PageUp => at + count - 5,
        Key::PageDown => at + 5,
        Key::Home => 0,
        Key::End => count - 1,
        Key::Text(text) => match text.parse::<u32>() {
            // Two digits after each other make one number.
            Ok(digit) if digit < 10 => {
                let both = at % 10 * 10 + digit;
                if at < 10 && both < count { both } else { digit }
            }
            _ => return false,
        },
        Key::Right if is_hour => {
            tx.focus("time-minute", true);
            return true;
        }
        Key::Left if !is_hour => {
            let mut alone = false;
            with(s, |open| alone = !open.has_date());
            tx.focus(if alone { KEY } else { "time-hour" }, true);
            return true;
        }
        Key::Enter => {
            finish(s, tx);
            return true;
        }
        _ => return false,
    } % count;
    with(s, |open| open.set(is_hour, next));
    let (scope, unit) = if is_hour {
        ("time-hour", "hour")
    } else {
        ("time-minute", "minute")
    };
    tx.scroll_into_view_in(scope, format!("{unit}-{next}"));
    true
}

pub(super) fn scene(s: &mut State, kind: Kind) {
    let (value, min) = match kind {
        Kind::Date => ("2026-12-29", "2026-12-07"),
        Kind::Month => ("2026-12", ""),
        Kind::Week => ("2026-W51", ""),
        Kind::Time => ("11:04", "09:00"),
        Kind::DateTime => ("2026-12-29T11:04", ""),
    };
    let view_id = solene_core::ViewId::new(12);
    super::scene_page(s, 12);
    s.handle_engine_event(solene_engine::EngineEvent::DateRequested(DateRequest {
        view_id,
        kind,
        value: value.into(),
        min: min.into(),
        max: String::new(),
    }));
    if let Some((at, Picker::Date(open))) = s.parts.tools.pickers.get_mut(&view_id) {
        *at = (220.0, 120.0);
        open.week_start = 0;
        open.today = Date {
            day: 24,
            month: 12,
            year: 2026,
        };
    }
}
