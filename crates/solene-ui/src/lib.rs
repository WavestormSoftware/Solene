pub mod theme;

pub(crate) mod app;
pub(crate) mod icons;
pub(crate) mod input_map;
pub(crate) mod keyring;
pub(crate) mod launch;
pub(crate) mod parts;
mod shell;
mod started;
pub(crate) mod state;
pub(crate) mod ui;
pub(crate) mod view;

pub use app::{RunOptions, run, run_with_options};
pub use started::{addresses_from_args, are_safe};
