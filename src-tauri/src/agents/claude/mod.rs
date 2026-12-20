//! Claude Code as an agent (M5-007, ADR-0024, ADR-0027): the user's own program, started
//! without a shell, in an empty folder, without a tool of its own.

pub mod door;
#[cfg(test)]
mod door_tests;
pub mod find;
pub mod process;
pub mod stream;
#[cfg(test)]
mod stream_tests;

pub use process::ClaudeCode;
