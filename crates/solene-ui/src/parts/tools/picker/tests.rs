use rune::Key;
use solene_core::ViewId;
use solene_engine::{
    DateInputKind, DateRequest, EngineCommand, EngineEvent, SelectItem, SelectRequest,
};

use super::super::testing::*;

const VIEW: ViewId = ViewId::new(4);

fn select(labels: &[(&str, &str, bool)]) -> EngineEvent {
    let items = labels
        .iter()
        .enumerate()
        .map(|(n, (label, group, on))| SelectItem {
            id: n as u32 + 10,
            label: (*label).into(),
            group: (*group).into(),
            selected: n == 1,
            disabled: !on,
        });
    EngineEvent::SelectRequested(SelectRequest {
        view_id: VIEW,
        x: 40.0,
        y: 60.0,
        min_width: 200.0,
        items: items.collect(),
    })
}

fn fruit() -> EngineEvent {
    select(&[
        ("Apple", "", true),
        ("Banana", "Yellow", true),
        ("Lemon", "Yellow", false),
        ("Blueberry", "Blue", true),
        ("Blackberry", "Blue", true),
    ])
}

fn date(kind: DateInputKind, value: &str, min: &str, max: &str) -> EngineEvent {
    EngineEvent::DateRequested(DateRequest {
        view_id: VIEW,
        kind,
        value: value.into(),
        min: min.into(),
        max: max.into(),
    })
}

fn chosen(rt: &mut Rt) -> Option<u32> {
    match rt.take().as_slice() {
        [
            EngineCommand::AnswerSelect {
                view_id: VIEW, id, ..
            },
        ] => *id,
        other => panic!("{other:?}"),
    }
}

fn dated(rt: &mut Rt) -> Option<String> {
    match rt.take().as_slice() {
        [
            EngineCommand::AnswerDate {
                view_id: VIEW,
                value,
                ..
            },
        ] => value.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_select_takes_a_press_and_gives_the_keyboard_back() {
    let mut rt = Rt::with_page(4);
    rt.tell(fruit());
    assert_eq!(rt.focused().as_deref(), Some("page-picker"));
    assert_eq!(rt.ticked("pick-1"), Some(true));
    rt.click("pick-2");
    assert!(rt.take().is_empty() && rt.shows("page-picker"));
    rt.click("pick-3");
    assert_eq!(chosen(&mut rt), Some(13));
    assert!(!rt.shows("page-picker"));
    assert_eq!(rt.focused().as_deref(), Some("page-surface"));
}

#[test]
fn a_select_works_from_the_keyboard() {
    let mut rt = Rt::with_page(4);
    // Down passes the disabled lemon.
    rt.tell(fruit());
    rt.press(Key::Down);
    rt.press(Key::Enter);
    assert_eq!(chosen(&mut rt), Some(13));
    // The same letter goes round, more letters look for a word.
    rt.tell(fruit());
    rt.typed("b");
    rt.typed("b");
    rt.press(Key::Enter);
    assert_eq!(chosen(&mut rt), Some(14));
    rt.tell(fruit());
    rt.typed("bla");
    rt.press(Key::Enter);
    assert_eq!(chosen(&mut rt), Some(14));
    rt.tell(fruit());
    rt.press(Key::Home);
    rt.press(Key::Enter);
    assert_eq!(chosen(&mut rt), Some(10));
    rt.tell(fruit());
    rt.press(Key::End);
    rt.press(Key::Enter);
    assert_eq!(chosen(&mut rt), Some(14));
    rt.tell(fruit());
    rt.press(Key::Escape);
    assert_eq!(chosen(&mut rt), None);
    assert!(!rt.shows("page-picker"));
}

#[test]
fn a_select_without_choices_can_only_be_left() {
    let mut rt = Rt::with_page(4);
    for request in [
        select(&[]),
        select(&[("No", "", false), ("Nor this", "", false)]),
    ] {
        rt.tell(request);
        for key in [Key::Down, Key::Up, Key::End] {
            rt.press(key);
        }
        rt.typed("n");
        rt.press(Key::Enter);
        assert_eq!(chosen(&mut rt), None);
    }
}

#[test]
fn a_page_that_moves_on_closes_its_picker_without_an_answer() {
    let mut rt = Rt::with_page(4);
    rt.tell(fruit());
    rt.tell(EngineEvent::PickerClosed { view_id: VIEW });
    assert!(!rt.shows("page-picker"));
    assert_eq!(rt.focused().as_deref(), Some("page-surface"));
    rt.tell(fruit());
    rt.tell(EngineEvent::LoadStarted {
        view_id: VIEW,
        url: "https://example.com/next".into(),
    });
    assert!(!rt.shows("page-picker"));
    assert!(
        !rt.take()
            .iter()
            .any(|c| matches!(c, EngineCommand::AnswerSelect { .. }))
    );
}

#[test]
fn a_colour_shows_on_the_page_before_it_is_chosen() {
    let mut rt = Rt::with_page(4);
    let ask = || EngineEvent::ColorRequested {
        view_id: VIEW,
        color: 0x2f_80ed,
    };
    let answers = |rt: &mut Rt| -> Vec<(Option<u32>, bool)> {
        let sent = rt.take().into_iter().map(|command| match command {
            EngineCommand::AnswerColor { color, done, .. } => (color, done),
            other => panic!("{other:?}"),
        });
        sent.collect()
    };
    rt.tell(ask());
    rt.press(Key::Right);
    let live = answers(&mut rt);
    assert!(matches!(live.as_slice(), [(Some(color), false)] if *color != 0x2f_80ed));
    rt.click("color-hex");
    rt.change(|s, _| {
        if let Some((_, super::Open::Color(open))) = super::open_mut(s) {
            open.write("#ff8000");
        }
    });
    rt.press(Key::Enter);
    assert_eq!(answers(&mut rt), [(Some(0xff_8000), true)]);

    rt.tell(ask());
    assert!(rt.shows("color-recent-ff8000"));
    rt.click("color-recent-ff8000");
    rt.press(Key::Escape);
    assert_eq!(answers(&mut rt), [(Some(0xff_8000), false), (None, true)]);
}

#[test]
fn dates_keep_to_the_limits_of_the_field() {
    let mut rt = Rt::with_page(4);
    let ask = || {
        date(
            DateInputKind::Date,
            "2026-12-10",
            "2026-12-07",
            "2026-12-20",
        )
    };
    rt.tell(ask());
    assert_eq!(rt.focused().as_deref(), Some("page-picker"));
    rt.click("day-2026-12-06");
    assert!(rt.take().is_empty());
    rt.click("day-2026-12-15");
    assert_eq!(dated(&mut rt).as_deref(), Some("2026-12-15"));

    rt.tell(ask());
    rt.press(Key::Up);
    rt.press(Key::Enter);
    assert!(rt.take().is_empty() && rt.shows("page-picker"));
    rt.press(Key::Down);
    rt.press(Key::Right);
    rt.press(Key::Enter);
    assert_eq!(dated(&mut rt).as_deref(), Some("2026-12-11"));

    rt.tell(ask());
    rt.click("date-clear");
    assert_eq!(dated(&mut rt).as_deref(), Some(""));
    rt.tell(ask());
    rt.press(Key::Escape);
    assert_eq!(dated(&mut rt), None);
}

#[test]
fn every_kind_of_date_answers_in_its_own_words() {
    let mut rt = Rt::with_page(4);
    rt.tell(date(DateInputKind::Week, "2026-W51", "", ""));
    rt.press(Key::Down);
    rt.press(Key::Enter);
    assert_eq!(dated(&mut rt).as_deref(), Some("2026-W52"));

    rt.tell(date(DateInputKind::Month, "2026-12", "", ""));
    rt.press(Key::Right);
    rt.press(Key::Enter);
    assert_eq!(dated(&mut rt).as_deref(), Some("2027-01"));

    rt.tell(date(DateInputKind::Time, "11:04", "", ""));
    rt.press(Key::Down);
    rt.press(Key::Right);
    rt.press(Key::Up);
    rt.press(Key::Enter);
    assert_eq!(dated(&mut rt).as_deref(), Some("12:03"));

    rt.tell(date(DateInputKind::DateTime, "2026-12-29T11:04", "", ""));
    rt.click("day-2026-12-30");
    assert!(rt.take().is_empty() && rt.shows("page-picker"));
    rt.click("date-done");
    assert_eq!(dated(&mut rt).as_deref(), Some("2026-12-30T11:04"));
}

#[test]
fn the_title_leads_to_other_years() {
    let mut rt = Rt::with_page(4);
    rt.tell(date(DateInputKind::Date, "2026-12-29", "", ""));
    rt.click("date-title");
    rt.click("date-title");
    rt.click("year-2024");
    rt.click("month-2024-2");
    assert!(rt.take().is_empty());
    assert!(rt.shows("day-2024-02-29"));
    rt.press(Key::Enter);
    assert_eq!(dated(&mut rt).as_deref(), Some("2024-02-29"));
}
