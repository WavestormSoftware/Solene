//! Passwords: generating strong ones and judging typed ones.

mod generate;
mod strength;

pub use generate::{PasswordOptions, generate};
pub use strength::{Strength, strength};
