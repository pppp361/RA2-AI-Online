//! JSON Lines control of one GPU-free skirmish. A tool module beside the
//! engine: it reads the simulation's own owners and issues its commands
//! through them.

mod command;
mod live;
mod observe;
pub mod protocol;
mod session;

pub use command::{Order, Request};
pub use live::{LivePlayer, ground_symbol, resource_symbol};
pub use observe::{BuildOption, Event, Factory, FinishReason, House, Object, Observation};
pub use protocol::Outcome;
pub use session::{Session, SessionOptions};

#[cfg(all(test, tests_play_cli))]
#[path = "tests.rs"]
mod tests;
