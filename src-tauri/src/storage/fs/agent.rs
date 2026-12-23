//! What an agent's session may read, list, search (M5-007, ADR-0027), and change
//! (M5-019). The check and the reading are one act here, and a blocked item is left out
//! of lists and searches, so neither rests on the agent's program. Goes by names and real paths: a secret in an
//! ordinary file, or a hard link with another name, gets past it (Agent Threat Model).

use std::{
    fs,
    path::{Component, Path, PathBuf},
    time::{Duration, Instant},
};

use super::{FsError, PathRule, ProjectRoot, RelPath, SKIPPED_FOLDERS, Stamp, read_whole};

/// Blocked as a file or folder of exactly this name, compared without case.
pub const BLOCKED_NAMES: [&str; 9] = [
    ".liurium",
    ".git",
    ".ssh",
    ".aws",
    ".env",
    ".netrc",
    ".npmrc",
    ".git-credentials",
    ".pypirc",
];
pub const BLOCKED_STARTS: [&str; 3] = [".env.", "id_rsa", "id_ed25519"];
pub const BLOCKED_ENDS: [&str; 6] = [".pem", ".key", ".pfx", ".p12", ".kdbx", ".tfvars"];

/// `name` is in lower case, as in `Names`.
fn blocked_name(name: &str) -> bool {
    BLOCKED_NAMES.contains(&name)
        || BLOCKED_STARTS.iter().any(|start| name.starts_with(start))
        || BLOCKED_ENDS.iter().any(|end| name.ends_with(end))
}

/// The names of a path below the root, in lower case.
type Names = Vec<String>;

fn names(rel: &RelPath) -> Names {
    rel.parts().map(str::to_lowercase).collect()
}

/// What the user blocked on top of the fixed names.
#[derive(Debug, Clone, Default)]
pub struct Blocked(Vec<Names>);

impl Blocked {
    /// An entry that is a link also blocks where it leads.
    pub fn new(root: &ProjectRoot, own: &[RelPath]) -> Self {
        Self(
            own.iter()
                .flat_map(|rel| {
                    let real = root.resolve(rel).ok().and_then(|real| root.names_of(&real));
                    [Some(names(rel)), real].into_iter().flatten()
                })
                // An empty one would be the project itself, and block everything.
                .filter(|entry| !entry.is_empty())
                .collect(),
        )
    }

    fn blocks(&self, path: &Names) -> bool {
        path.iter().any(|name| blocked_name(name))
            || self.0.iter().any(|entry| path.starts_with(entry))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    /// `None` for a folder.
    pub len: Option<u64>,
}

#[derive(Debug, Clone, Copy)]
pub struct SearchLimits {
    pub matches: usize,
    pub files: usize,
    /// Larger files are passed over.
    pub file_len: u64,
    pub depth: usize,
    pub time: Duration,
}

impl SearchLimits {
    pub const DEFAULT: Self = Self {
        matches: 200,
        files: 50_000,
        file_len: 2 * 1024 * 1024,
        depth: 64,
        time: Duration::from_secs(10),
    };
}

/// How much of a line a match shows.
const LINE_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub path: String,
    /// Counted from 1.
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Matches {
    pub found: Vec<Match>,
    /// A limit ended the search early, or a folder could not be read.
    pub incomplete: bool,
}

impl ProjectRoot {
    /// The names between the root and `real`; `None` when one is no text.
    fn names_of(&self, real: &Path) -> Option<Names> {
        real.components()
            .skip(self.path.components().count())
            .map(|part| match part {
                Component::Normal(name) => name.to_str().map(str::to_lowercase),
                _ => None,
            })
            .collect()
    }

    /// Where `rel` really is, unless it is blocked, as written or as it really is.
    fn open_to_agents(&self, rel: &RelPath, blocked: &Blocked) -> Result<PathBuf, FsError> {
        if blocked.blocks(&names(rel)) {
            return Err(FsError::Protected);
        }
        let real = self.resolve(rel)?;
        match self.names_of(&real) {
            Some(names) if !blocked.blocks(&names) => Ok(real),
            _ => Err(FsError::Protected),
        }
    }

    /// Where an agent may write `rel` (M5-019): checked as reading is, and never in
    /// `.liurium` or `.git`. Returns the real path below the root, so a file has one
    /// name, whichever link the agent went through. Parts that do not exist yet are kept
    /// as given.
    pub fn place_for_agent(&self, rel: &RelPath, blocked: &Blocked) -> Result<RelPath, FsError> {
        self.open_to_agents(rel, blocked)?;
        let real = self.writable(rel)?;
        let below = real
            .strip_prefix(&self.path)
            .map_err(|_| FsError::OutsideRoot)?;
        let mut place: Option<RelPath> = None;
        for part in below.components() {
            let Component::Normal(name) = part else {
                return Err(FsError::OutsideRoot);
            };
            let name = name
                .to_str()
                .ok_or(FsError::InvalidPath(PathRule::Character))?;
            place = Some(match place {
                Some(parent) => parent.child(name)?,
                None => RelPath::name(name)?,
            });
        }
        // The project itself is no file.
        place.ok_or(FsError::WrongKind)
    }

    pub fn read_for_agent(
        &self,
        rel: &RelPath,
        blocked: &Blocked,
        max_len: u64,
    ) -> Result<(Vec<u8>, Stamp), FsError> {
        read_whole(&self.open_to_agents(rel, blocked)?, max_len)
    }

    /// Files and folders directly in `folder`, or at the top of the project, folders
    /// first. What may not be read is not named.
    pub fn list_for_agent(
        &self,
        folder: Option<&RelPath>,
        blocked: &Blocked,
    ) -> Result<Vec<Listed>, FsError> {
        let real = match folder {
            Some(rel) => self.open_to_agents(rel, blocked)?,
            None => self.path.clone(),
        };
        if !fs::metadata(&real)?.is_dir() {
            return Err(FsError::WrongKind);
        }
        let mut items = Vec::new();
        for entry in fs::read_dir(&real)? {
            let Ok(name) = entry?.file_name().into_string() else {
                continue;
            };
            let rel = match folder {
                Some(parent) => parent.child(&name),
                None => RelPath::name(&name),
            };
            // Follows links, so one that leads outside is not named either.
            let Ok(metadata) = rel
                .and_then(|rel| self.open_to_agents(&rel, blocked))
                .and_then(|real| Ok(fs::metadata(real)?))
            else {
                continue;
            };
            items.push(Listed {
                name,
                len: metadata.is_file().then_some(metadata.len()),
            });
        }
        items.sort_by_key(|item| (item.len.is_some(), item.name.to_lowercase()));
        Ok(items)
    }

    /// Lines that hold `text`, without case, in a file, a folder, or the whole project.
    /// Links are not followed, so nothing is found twice. Package and build folders are
    /// passed over unless the search starts in one.
    pub fn search_for_agent(
        &self,
        start: Option<&RelPath>,
        text: &str,
        blocked: &Blocked,
        limits: SearchLimits,
    ) -> Result<Matches, FsError> {
        let real = match start {
            Some(rel) => self.open_to_agents(rel, blocked)?,
            None => self.path.clone(),
        };
        let wanted = text.to_lowercase();
        let until = Instant::now() + limits.time;
        let mut files = 0;
        let mut matches = Matches::default();
        // Depth first; pushed in reverse, so items come in the order of their names.
        let mut open = vec![(start.cloned(), real, 0)];
        while let Some((rel, real, depth)) = open.pop() {
            if Instant::now() >= until || files >= limits.files {
                matches.incomplete = true;
                break;
            }
            let Ok(metadata) = fs::metadata(&real) else {
                matches.incomplete = true;
                continue;
            };
            if let Some(rel) = rel.as_ref().filter(|_| metadata.is_file()) {
                files += 1;
                if !search_file(rel, &real, &wanted, limits, &mut matches) {
                    break;
                }
                continue;
            }
            let entries = match fs::read_dir(&real) {
                Ok(entries) if depth < limits.depth => entries,
                _ => {
                    matches.incomplete = true;
                    continue;
                }
            };
            let mut inside: Vec<_> = entries
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    let kind = entry.file_type().ok()?;
                    let name = entry.file_name().into_string().ok()?;
                    let passed =
                        kind.is_dir() && SKIPPED_FOLDERS.contains(&name.to_lowercase().as_str());
                    let child = match &rel {
                        Some(parent) => parent.child(&name),
                        None => RelPath::name(&name),
                    }
                    .ok()?;
                    (!kind.is_symlink() && !passed).then_some(child)
                })
                .collect();
            inside.sort_by_key(names);
            for child in inside.into_iter().rev() {
                if let Ok(real) = self.open_to_agents(&child, blocked) {
                    open.push((Some(child), real, depth + 1));
                }
            }
        }
        Ok(matches)
    }
}

/// `false` once there are enough matches.
fn search_file(
    rel: &RelPath,
    real: &Path,
    wanted: &str,
    limits: SearchLimits,
    matches: &mut Matches,
) -> bool {
    // Too large, gone, or held by another program: the rest is still worth finding.
    let Ok((bytes, _)) = read_whole(real, limits.file_len) else {
        matches.incomplete = true;
        return true;
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return true;
    };
    for (at, line) in text.lines().enumerate() {
        if !line.to_lowercase().contains(wanted) {
            continue;
        }
        if matches.found.len() >= limits.matches {
            matches.incomplete = true;
            return false;
        }
        matches.found.push(Match {
            path: rel.to_string(),
            line: at + 1,
            text: line.trim().chars().take(LINE_CHARS).collect(),
        });
    }
    true
}
