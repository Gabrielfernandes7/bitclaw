//! BrickBot como biblioteca: o core de agente.

#[cfg(feature = "http")]
pub mod adapters;
pub mod core;
pub mod toolkit;

// Caminhos antigos, mantidos durante a refatoração.
#[cfg(feature = "http")]
pub use adapters::ollama;
pub use core::{agent, config, context, models, sandbox, session};
pub use core::skill as skills;
pub use core::tool as tools;
pub use toolkit::script;
