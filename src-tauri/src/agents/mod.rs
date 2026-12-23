//! Coding agents (M5-006): what a provider must offer, and the sessions that run one.
//! Independent of Tauri. Everything an agent sends is untrusted; what it may do is
//! decided here and never by the agent's own program (ADR-0025).

pub mod claude;
#[cfg(test)]
pub mod fake;
pub mod provider;
pub mod reading;
#[cfg(test)]
mod reading_tests;
pub mod session;
#[cfg(test)]
mod tests;
pub mod writing;
#[cfg(test)]
mod writing_tests;

pub use provider::{AgentProvider, Availability, Provider};
pub use session::Sessions;
