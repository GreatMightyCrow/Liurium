//! Old texts of notes, kept before an agent changes them (M5-015, Meeting Place Threat
//! Model): `.liurium/agent/<UTC time>/<n>.md`, one folder per connection. They come back
//! only on the user's word. A project can come from anywhere, so a link at any of these
//! places is refused, and only files with exactly these names are read or deleted.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    FsError, ProjectRoot, create_file,
    organize::{Ignored, create_real_dir, free_stamp, ignore},
    read_whole,
};

/// Inside `.liurium`.
pub const AGENT_DIR: &str = "agent";

/// All kept texts of a project together.
const MOST_BYTES: u64 = 200 * 1024 * 1024;

const AGENT_IGNORE: Ignored = (
    "# Old texts of notes that agents changed; the oldest go by themselves.",
    "agent/",
);

/// Where a kept text is: `<folder>/<number>`, as the list of changes stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptText {
    pub folder: String,
    number: u32,
}

impl KeptText {
    /// Reads the stored form. The list can come from anywhere, so nothing but a time
    /// and a number gets through.
    pub fn parse(text: &str) -> Option<Self> {
        let (folder, number) = text.split_once('/')?;
        age(folder)?;
        Some(Self {
            folder: folder.to_owned(),
            number: digits(number)?,
        })
    }

    pub fn stored(&self) -> String {
        format!("{}/{}", self.folder, self.number)
    }

    fn file(&self) -> String {
        format!("{}.md", self.number)
    }
}

fn digits(text: &str) -> Option<u32> {
    let plain = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    // No second way to write the same number.
    let plain = plain && (text == "0" || !text.starts_with('0'));
    if plain { text.parse().ok() } else { None }
}

/// `20261217T150000Z` or `20261217T150000Z-2`, as something to sort by.
pub(super) fn age(folder: &str) -> Option<(&str, u32)> {
    let (stamp, count) = match folder.split_once('-') {
        Some((stamp, count)) => (stamp, digits(count)?),
        None => (folder, 1),
    };
    let bytes = stamp.as_bytes();
    let fits = bytes.len() == 16
        && bytes.iter().enumerate().all(|(place, byte)| match place {
            8 => *byte == b'T',
            15 => *byte == b'Z',
            _ => byte.is_ascii_digit(),
        });
    fits.then_some((stamp, count))
}

/// The number of a kept text's file.
fn number_of(name: &str) -> Option<u32> {
    digits(name.strip_suffix(".md")?)
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir() && !meta.is_symlink())
}

struct Folder {
    name: String,
    files: Vec<PathBuf>,
    bytes: u64,
    last: u32,
}

/// The kept texts of one folder; anything else in it is left out.
fn look_into(dir: &Path, name: &str) -> Result<Folder, FsError> {
    let mut found = Folder {
        name: name.to_owned(),
        files: Vec::new(),
        bytes: 0,
        last: 0,
    };
    for entry in fs::read_dir(dir.join(name))? {
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        let number = entry.file_name().to_str().and_then(number_of);
        if let Some(number) = number.filter(|_| meta.file_type().is_file()) {
            found.files.push(entry.path());
            found.bytes += meta.len();
            found.last = found.last.max(number);
        }
    }
    Ok(found)
}

/// Oldest first.
fn folders(dir: &Path) -> Result<Vec<Folder>, FsError> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        if let Ok(name) = entry?.file_name().into_string()
            && age(&name).is_some()
            && is_real_dir(&dir.join(&name))
        {
            names.push(name);
        }
    }
    names.sort_by(|a, b| age(a).cmp(&age(b)));
    names.iter().map(|name| look_into(dir, name)).collect()
}

impl ProjectRoot {
    /// Keeps a text in this connection's folder, or in a new one. `here` are the folders
    /// of all agents connected now, whose texts stay; those of others go, oldest first,
    /// when there is no room.
    pub fn keep_text(
        &self,
        folder: Option<&str>,
        here: &[String],
        bytes: &[u8],
    ) -> Result<KeptText, FsError> {
        self.keep_within(folder, here, bytes, MOST_BYTES)
    }

    pub(super) fn keep_within(
        &self,
        folder: Option<&str>,
        here: &[String],
        bytes: &[u8],
        most: u64,
    ) -> Result<KeptText, FsError> {
        let liurium = self.liurium_dir()?.ok_or(FsError::NotFound)?;
        let dir = liurium.join(AGENT_DIR);
        create_real_dir(&dir)?;
        ignore(&liurium, AGENT_IGNORE)?;
        let name = folder.map_or_else(|| free_stamp(&dir), str::to_owned);
        if age(&name).is_none() {
            return Err(FsError::WrongKind);
        }
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let all = folders(&dir)?;
        let mut used: u64 = all.iter().map(|folder| folder.bytes).sum();
        for old in &all {
            if used.saturating_add(len) <= most {
                break;
            }
            if old.name == name || here.contains(&old.name) {
                continue;
            }
            for file in &old.files {
                fs::remove_file(file)?;
            }
            used -= old.bytes;
            // Stays when there is something else in it.
            let _ = fs::remove_dir(dir.join(&old.name));
        }
        if used.saturating_add(len) > most {
            return Err(FsError::TooLarge { len, max: most });
        }
        create_real_dir(&dir.join(&name))?;
        let last = all.iter().find(|one| one.name == name);
        let kept = KeptText {
            number: last.map_or(0, |one| one.last).saturating_add(1),
            folder: name,
        };
        create_file(&dir.join(&kept.folder).join(kept.file()), bytes)?;
        Ok(kept)
    }

    fn kept_path(&self, kept: &KeptText) -> Result<PathBuf, FsError> {
        let dir = self
            .liurium_dir()?
            .ok_or(FsError::NotFound)?
            .join(AGENT_DIR);
        let folder = dir.join(&kept.folder);
        let file = folder.join(kept.file());
        let meta = match fs::symlink_metadata(&file) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(FsError::NotFound);
            }
            Err(error) => return Err(error.into()),
        };
        if is_real_dir(&dir) && is_real_dir(&folder) && meta.file_type().is_file() {
            Ok(file)
        } else {
            Err(FsError::IsLink)
        }
    }

    /// Whether the text is still there.
    pub fn has_kept(&self, kept: &KeptText) -> bool {
        self.kept_path(kept).is_ok()
    }

    pub fn kept_text(&self, kept: &KeptText, max_len: u64) -> Result<Vec<u8>, FsError> {
        Ok(read_whole(&self.kept_path(kept)?, max_len)?.0)
    }

    /// Takes back a copy whose change did not happen. Best effort: one left behind is
    /// in nobody's way.
    pub fn forget_kept(&self, kept: &KeptText) {
        if let Ok(path) = self.kept_path(kept) {
            let _ = fs::remove_file(path);
        }
    }
}
