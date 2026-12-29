//! Tab policies as pure functions: sleeping, recent order, groups.

mod groups;
mod recent;
mod sleep;

pub use groups::{Group, GroupId, Strip};
pub use recent::{RecentOrder, Switcher};
pub use sleep::{
    Memory, Pressure, SleepPolicy, Stall, TabFacts, parse_meminfo, parse_psi, pressure,
    system_pressure, tabs_to_sleep,
};
