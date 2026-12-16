//! Coding agents (M5-006): what a provider must offer, and the sessions that run one.
//! Independent of Tauri. Everything an agent sends is untrusted; what it may do is
//! decided here and never by the agent's own program (ADR-0025).

#[cfg(test)]
mod fake;
pub mod provider;
pub mod session;
#[cfg(test)]
mod tests;

pub use provider::{AgentProvider, Availability, Provider};
pub use session::Sessions;
