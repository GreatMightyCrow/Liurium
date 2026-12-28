//! What the helper and the running Liurium say to each other: one JSON value per line.

use std::{
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// In Liurium's app data folder: where the running Liurium can be reached.
pub const DOOR_FILE: &str = "agent-door.json";

/// New at every start. Both values are random, so another Windows user can neither find
/// nor copy the pipe, and the key proves that the helper could read this file.
#[derive(Clone, Serialize, Deserialize)]
pub struct Door {
    pub pipe: String,
    pub key: String,
}

impl Door {
    pub fn read(app_dir: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(app_dir.join(DOOR_FILE)).ok()?;
        serde_json::from_str(&text).ok()
    }
}

/// What an agent's program says about itself. Untrusted, and shown as text only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Who {
    /// The folder the agent works in.
    pub folder: PathBuf,
    pub name: String,
    pub version: String,
    /// The name its program gives in MCP, such as `claude-code`; only to find the wake
    /// hooks of the same program (M5-020).
    #[serde(default)]
    pub program: String,
}

#[derive(Serialize, Deserialize)]
pub struct Hello {
    pub key: String,
    pub who: Who,
    /// Set by a wake hook (M5-020): the agent's session in its program. Such a
    /// connection calls nothing; it waits to be told `Wake`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep: Option<String>,
}

/// What a waiting wake hook is told (M5-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Wake {
    /// The user mentioned the agent.
    ByUser,
    /// Another agent mentioned it.
    ByAgent,
    /// A newer hook of the same session waits now.
    Replaced,
}

/// The answer to `Hello`.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Welcome {
    Come,
    Refused(String),
}

#[derive(Serialize, Deserialize)]
pub struct Call {
    pub id: u64,
    pub tool: String,
    pub arguments: Value,
}

/// `Err` is a sentence for the agent.
#[derive(Serialize, Deserialize)]
pub struct Answer {
    pub id: u64,
    pub result: Result<String, String>,
}

/// The next line, at most `limit` bytes long; `None` at the end. A longer line is an
/// error and not cut, because half a message means nothing.
pub async fn read<T: DeserializeOwned>(
    from: &mut (impl AsyncBufRead + Unpin),
    limit: usize,
) -> io::Result<Option<T>> {
    let mut line = Vec::new();
    let most = u64::try_from(limit).unwrap_or(u64::MAX);
    let read = from.take(most).read_until(b'\n', &mut line).await?;
    if read == 0 {
        return Ok(None);
    }
    if line.last() != Some(&b'\n') {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(serde_json::from_slice(&line)?))
}

pub async fn write(to: &mut (impl AsyncWrite + Unpin), value: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    to.write_all(&line).await?;
    to.flush().await
}
