//! Which background tabs to put to sleep.

use solene_core::TabId;
use std::time::Duration;

/// From `/proc/meminfo`, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
}

pub fn parse_meminfo(text: &str) -> Option<Memory> {
    let field = |name: &str| {
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
        let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
        kib.checked_mul(1024)
    };
    Some(Memory {
        total: field("MemTotal").filter(|total| *total > 0)?,
        available: field("MemAvailable")?,
    })
}

/// From `/proc/pressure/memory`: the share of the last ten seconds, in
/// percent, in which work waited for memory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stall {
    /// At least one task waited.
    pub some: f32,
    /// Nothing else could run either.
    pub full: f32,
}

pub fn parse_psi(text: &str) -> Option<Stall> {
    let average = |kind: &str| -> Option<f32> {
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix(kind)?.strip_prefix(' '))?;
        let value = line
            .split(' ')
            .find_map(|word| word.strip_prefix("avg10="))?;
        value.parse().ok().filter(|v: &f32| v.is_finite())
    };
    Some(Stall {
        some: average("some")?,
        full: average("full").unwrap_or(0.0),
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pressure {
    #[default]
    None,
    Moderate,
    Critical,
}

pub fn pressure(memory: Option<Memory>, stall: Option<Stall>) -> Pressure {
    const GIB: u64 = 1 << 30;
    let from_memory = memory.map_or(Pressure::None, |memory| {
        // A share alone would call 6 GB free on a large machine a shortage.
        let below = |percent: u64, limit: u64| {
            memory.available < limit && memory.available / 100 * 100 < memory.total / 100 * percent
        };
        if below(5, GIB) {
            Pressure::Critical
        } else if below(15, 3 * GIB) {
            Pressure::Moderate
        } else {
            Pressure::None
        }
    });
    let from_stall = stall.map_or(Pressure::None, |stall| {
        if stall.full >= 10.0 || stall.some >= 40.0 {
            Pressure::Critical
        } else if stall.some >= 10.0 {
            Pressure::Moderate
        } else {
            Pressure::None
        }
    });
    from_memory.max(from_stall)
}

/// Reads this computer's state. Missing files count as no pressure.
pub fn system_pressure() -> Pressure {
    let read = |path| std::fs::read_to_string(path).ok();
    pressure(
        read("/proc/meminfo").and_then(|text| parse_meminfo(&text)),
        read("/proc/pressure/memory").and_then(|text| parse_psi(&text)),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabFacts {
    pub id: TabId,
    /// Time since the tab was last on screen.
    pub idle: Duration,
    /// On screen in any window.
    pub visible: bool,
    pub asleep: bool,
    pub pinned: bool,
    pub audible: bool,
    /// Uses the camera, the microphone or shares the screen.
    pub capturing: bool,
    /// Has text the user typed and did not send.
    pub has_typed_text: bool,
    pub downloading: bool,
    /// The user asked to keep this site awake.
    pub kept_awake: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepPolicy {
    /// `None` lets tabs sleep only when memory runs short.
    pub idle_after: Option<Duration>,
    pub keep_pinned: bool,
}

impl Default for SleepPolicy {
    fn default() -> Self {
        Self {
            idle_after: Some(Duration::from_secs(2 * 3600)),
            keep_pinned: true,
        }
    }
}

/// Tabs to put to sleep now, longest unused first. Under moderate pressure at
/// most a quarter of the candidates go at once, so memory can recover first.
pub fn tabs_to_sleep(tabs: &[TabFacts], policy: SleepPolicy, pressure: Pressure) -> Vec<TabId> {
    let mut candidates: Vec<&TabFacts> = tabs
        .iter()
        .filter(|tab| {
            let busy = tab.visible
                || tab.asleep
                || tab.audible
                || tab.capturing
                || tab.has_typed_text
                || tab.downloading
                || tab.kept_awake;
            !busy && !(tab.pinned && policy.keep_pinned)
        })
        .collect();
    candidates.sort_by(|a, b| b.idle.cmp(&a.idle).then(a.id.cmp(&b.id)));

    let idle_enough = |tab: &TabFacts| policy.idle_after.is_some_and(|limit| tab.idle >= limit);
    let (needed, shortest) = match pressure {
        Pressure::None => (0, Duration::MAX),
        Pressure::Moderate => (candidates.len().div_ceil(4), Duration::from_secs(600)),
        Pressure::Critical => (candidates.len(), Duration::from_secs(30)),
    };
    candidates
        .iter()
        .enumerate()
        .filter(|(index, tab)| idle_enough(tab) || (*index < needed && tab.idle >= shortest))
        .map(|(_, tab)| tab.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::Gen;

    fn tab(id: u64, idle_minutes: u64) -> TabFacts {
        TabFacts {
            id: TabId::new(id),
            idle: Duration::from_secs(idle_minutes * 60),
            visible: false,
            asleep: false,
            pinned: false,
            audible: false,
            capturing: false,
            has_typed_text: false,
            downloading: false,
            kept_awake: false,
        }
    }

    fn ids(tabs: &[TabFacts], policy: SleepPolicy, pressure: Pressure) -> Vec<u64> {
        tabs_to_sleep(tabs, policy, pressure)
            .iter()
            .map(|id| id.get())
            .collect()
    }

    #[test]
    fn reads_proc_files() {
        let text = "MemTotal:       16000000 kB\nMemFree: 1 kB\nMemAvailable:    8000000 kB\n";
        let memory = parse_meminfo(text).unwrap();
        assert_eq!(
            (memory.total, memory.available),
            (16_384_000_000, 8_192_000_000)
        );
        assert_eq!(parse_meminfo("MemTotal: 5 kB"), None);
        let psi = "some avg10=12.50 avg60=1.00 avg300=0.10 total=5\nfull avg10=2.25 avg60=0.00 avg300=0.00 total=1\n";
        assert_eq!(
            parse_psi(psi),
            Some(Stall {
                some: 12.5,
                full: 2.25
            })
        );
        assert_eq!(parse_psi("some avg10=NaN"), None);
        let mut g = Gen::new(15);
        for _ in 0..3000 {
            let junk = g.text(
                &[
                    "MemTotal",
                    "MemAvailable",
                    ":",
                    " ",
                    "kB",
                    "99999999999999999999",
                    "some",
                    "avg10=",
                    "\n",
                ],
                12,
            );
            parse_meminfo(&junk);
            parse_psi(&junk);
        }
    }

    #[test]
    fn pressure_levels() {
        let gib = |total: u64, available: u64| {
            Some(Memory {
                total: total << 30,
                available: available << 30,
            })
        };
        assert_eq!(pressure(None, None), Pressure::None);
        assert_eq!(pressure(gib(16, 8), None), Pressure::None);
        assert_eq!(pressure(gib(64, 6), None), Pressure::None);
        assert_eq!(pressure(gib(16, 1), None), Pressure::Moderate);
        assert_eq!(pressure(gib(16, 0), None), Pressure::Critical);
        let stall = |some, full| Some(Stall { some, full });
        assert_eq!(pressure(gib(16, 8), stall(15.0, 1.0)), Pressure::Moderate);
        assert_eq!(pressure(gib(16, 8), stall(15.0, 12.0)), Pressure::Critical);
    }

    #[test]
    fn idle_tabs_sleep_and_busy_ones_never_do() {
        let policy = SleepPolicy::default();
        assert_eq!(
            ids(
                &[tab(1, 119), tab(2, 120), tab(3, 500)],
                policy,
                Pressure::None
            ),
            [3, 2]
        );
        let old = tab(9, 100_000);
        let busy = [
            TabFacts {
                visible: true,
                ..old
            },
            TabFacts {
                asleep: true,
                ..old
            },
            TabFacts {
                audible: true,
                ..old
            },
            TabFacts {
                capturing: true,
                ..old
            },
            TabFacts {
                has_typed_text: true,
                ..old
            },
            TabFacts {
                downloading: true,
                ..old
            },
            TabFacts {
                kept_awake: true,
                ..old
            },
            TabFacts {
                pinned: true,
                ..old
            },
        ];
        assert!(ids(&busy, policy, Pressure::Critical).is_empty());
        let unpinned = SleepPolicy {
            keep_pinned: false,
            ..policy
        };
        assert_eq!(ids(&busy, unpinned, Pressure::None), [9]);
    }

    #[test]
    fn pressure_takes_the_oldest_first() {
        let tabs: Vec<_> = (1..=8).map(|n| tab(n, n * 5)).collect();
        let never = SleepPolicy {
            idle_after: None,
            keep_pinned: true,
        };
        assert!(ids(&tabs, never, Pressure::None).is_empty());
        assert_eq!(ids(&tabs, never, Pressure::Moderate), [8, 7]);
        assert_eq!(ids(&tabs, never, Pressure::Critical).len(), 8);
        assert!(
            ids(&[tab(1, 0)], never, Pressure::Critical).is_empty(),
            "just left"
        );
    }
}
