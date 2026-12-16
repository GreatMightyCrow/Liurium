//! The meeting place for agents outside Liurium, such as Claude Code or Codex in VS
//! Code (M5-012, ADR-0026). Their program starts `liurium.exe --agent-helper`, which
//! speaks MCP over stdin and stdout and passes each call through a named pipe to the
//! running Liurium. Only Liurium decides; the helper holds nothing.

pub mod guests;
pub mod helper;
pub mod protocol;
pub mod server;
#[cfg(test)]
mod tests;
pub mod tools;

pub use guests::{Guest, Guests};
pub use server::Host;
