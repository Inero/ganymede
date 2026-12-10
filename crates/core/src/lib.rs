//! Public entry point for Ganymede applications.
//!
//! ```no_run
//! use ganymede::{Ganymede, run};
//!
//! fn main() {
//!     run(|_| Ganymede);
//! }
//! ```

mod app;

pub use app::run;
pub use ganymede_bridge as bridge;
pub use ganymede_hermes as hermes;
pub use ganymede_renderer::Ganymede;
