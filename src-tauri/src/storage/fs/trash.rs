//! The trash of a project (M5-018): `.liurium/trash/<UTC time>/<old path>`, one folder
//! per delete, as `organize.rs` puts items there. Listing it, putting an item back, and
//! deleting for good, which only the user does, on their word in Liurium.
//!
//! The folder can come with a copied project, so it is untrusted: no link or junction
//! in it is ever followed, the page names an item only by its top-level name, and
//! every action finds the item again from that name. Deleting for good removes a link
//! itself, never what it points to.
//!
//! Known gaps (as in `mod.rs` and `organize.rs`): another local program swapping a
//! folder of the trash for a link between the look and the move, or creating exactly
//! the target name between the check and the rename. Deleting is not affected by the
//! first: `remove_dir_all` guards against that race itself.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
};

use super::{FsError, ProjectRoot, RelPath, kept::age, not_writable, organize::TRASH_DIR};

/// How deep the walk goes looking for an item; deeper chains end there.
const DEEPEST: usize = 64;

/// One delete in the trash, as found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trashed {
    /// Its name directly in the trash: what the page sends back.
    pub id: String,
    /// Where it was in the project; `None` when the trash does not tell.
    pub place: Option<RelPath>,
    pub folder: bool,
    /// A link or junction: never put back, only deleted (the link itself).
    pub link: bool,
    /// When it was deleted, from the folder's name: `2026-12-17T16:55:00Z`.
    pub deleted: Option<String>,
}

impl Trashed {
    /// What the list shows: the item's own name, or its folder's name in the trash.
    pub fn name(&self) -> &str {
        self.place.as_ref().map_or(&self.id, RelPath::file_name)
    }

    pub fn restorable(&self) -> bool {
        self.place.is_some() && !self.link
    }
}

/// The newest items of the trash, and how many it holds in all.
#[derive(Debug, Default)]
pub struct TrashList {
    pub items: Vec<Trashed>,
    pub total: usize,
}

/// What emptying the trash did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Emptied {
    pub removed: usize,
    /// Items that stayed: open in another program, or not allowed.
    pub left: usize,
}

impl ProjectRoot {
    /// At most `most` items, newest first; items without a time come last, by name.
    /// Names that are not text are left out of the list (emptying still removes them).
    pub fn trashed(&self, most: usize) -> Result<TrashList, FsError> {
        let Some(trash) = self.trash_dir()? else {
            return Ok(TrashList::default());
        };
        let mut names = Vec::new();
        for entry in fs::read_dir(&trash)? {
            if let Ok(name) = entry?.file_name().into_string() {
                names.push(name);
            }
        }
        names.sort_by(|a, b| Reverse(age(a)).cmp(&Reverse(age(b))).then_with(|| a.cmp(b)));
        let total = names.len();
        let mut items = Vec::new();
        for name in names.into_iter().take(most) {
            // Gone in between, or not readable: the next look shows it again.
            if let Ok(found) = find(&trash.join(&name), &name) {
                items.push(found.item);
            }
        }
        Ok(TrashList { items, total })
    }

    /// One item, found again from its name in the trash.
    pub fn trashed_item(&self, id: &str) -> Result<Trashed, FsError> {
        Ok(find(&self.top_of(id)?, id)?.item)
    }

    /// Puts an item back at `to`, creating the folders it needs. Nothing is replaced:
    /// a taken place fails with `AlreadyExists` before anything changes. The folders
    /// of that delete that are empty afterwards go.
    pub fn restore(&self, id: &str, to: &RelPath) -> Result<(), FsError> {
        let top = self.top_of(id)?;
        let found = find(&top, id)?;
        if found.item.link {
            return Err(FsError::IsLink);
        }
        if found.item.place.is_none() {
            return Err(FsError::WrongKind);
        }
        let target = match (self.new_entry(to), to.parent()) {
            // The folder it was in is gone, so its place is free.
            (Err(FsError::NotFound), Some(parent)) => {
                self.create_dir(&parent)?;
                self.new_entry(to)?
            }
            (other, _) => other?,
        };
        fs::rename(&found.path, &target).map_err(not_writable)?;
        let mut folder = found.path.parent();
        while let Some(dir) = folder.filter(|dir| dir.starts_with(&top)) {
            if fs::remove_dir(dir).is_err() {
                break;
            }
            folder = dir.parent();
        }
        Ok(())
    }

    /// A free name next to `to` for a taken place: `plan 2.md`, `Ideas 2`.
    pub fn free_name(&self, to: &RelPath, folder: bool) -> Result<RelPath, FsError> {
        for number in 2..1000 {
            let name = numbered(to.file_name(), folder, number);
            let candidate = match to.parent() {
                Some(parent) => parent.child(&name)?,
                None => RelPath::name(&name)?,
            };
            match self.new_entry(&candidate) {
                Ok(_) => return Ok(candidate),
                Err(FsError::AlreadyExists) => {}
                Err(error) => return Err(error),
            }
        }
        Err(FsError::AlreadyExists)
    }

    /// Deletes one item for good: everything below its name in the trash.
    pub fn delete_trashed(&self, id: &str) -> Result<(), FsError> {
        remove(&self.top_of(id)?)
    }

    /// Deletes everything in the trash for good, one top-level item at a time. What
    /// cannot go stays and is counted. The trash folder itself stays.
    pub fn empty_trash(&self) -> Result<Emptied, FsError> {
        let mut emptied = Emptied::default();
        let Some(trash) = self.trash_dir()? else {
            return Ok(emptied);
        };
        for entry in fs::read_dir(&trash)? {
            match remove(&entry?.path()) {
                Ok(()) => emptied.removed += 1,
                Err(_) => emptied.left += 1,
            }
        }
        Ok(emptied)
    }

    /// `.liurium/trash`, if it exists. Links at either place are refused.
    fn trash_dir(&self) -> Result<Option<PathBuf>, FsError> {
        let Some(liurium) = self.liurium_dir()? else {
            return Ok(None);
        };
        let trash = liurium.join(TRASH_DIR);
        match fs::symlink_metadata(&trash) {
            Ok(meta) if meta.is_dir() && !meta.is_symlink() => Ok(Some(trash)),
            Ok(_) => Err(FsError::WrongKind),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// The existing item named `id` directly in the trash. `id` is one plain name.
    fn top_of(&self, id: &str) -> Result<PathBuf, FsError> {
        RelPath::name(id)?;
        let trash = self.trash_dir()?.ok_or(FsError::NotFound)?;
        let top = trash.join(id);
        fs::symlink_metadata(&top)?;
        Ok(top)
    }
}

struct Found {
    item: Trashed,
    /// Where the item is now, inside the trash.
    path: PathBuf,
}

/// Goes down from `top` while a folder holds exactly one real folder: the item is
/// the first file, link, empty folder, or folder with more in it. A folder that held
/// only one subfolder when it was deleted shows as that subfolder; putting it back
/// gives the same files at the same place.
fn find(top: &Path, id: &str) -> Result<Found, FsError> {
    let deleted = age(id).map(|(stamp, _)| written(stamp));
    let meta = fs::symlink_metadata(top)?;
    let alone = |link: bool, folder: bool| Found {
        item: Trashed {
            id: id.to_owned(),
            // A loose file has its name as its place; the rest cannot be told.
            place: (!link && !folder).then(|| RelPath::name(id).ok()).flatten(),
            folder,
            link,
            deleted: deleted.clone(),
        },
        path: top.to_path_buf(),
    };
    if meta.is_symlink() {
        return Ok(alone(true, false));
    }
    if !meta.is_dir() {
        return Ok(alone(false, false));
    }
    let mut path = top.to_path_buf();
    let mut parts: Vec<String> = Vec::new();
    let (link, folder) = loop {
        let mut entries = fs::read_dir(&path)?;
        let (Some(only), None) = (entries.next().transpose()?, entries.next()) else {
            break (false, true);
        };
        let Ok(name) = only.file_name().into_string() else {
            break (false, true);
        };
        let meta = fs::symlink_metadata(only.path())?;
        path.push(&name);
        parts.push(name);
        if meta.is_symlink() {
            break (true, false);
        }
        if !meta.is_dir() {
            break (false, false);
        }
        if parts.len() >= DEEPEST {
            break (false, true);
        }
    };
    if parts.is_empty() {
        return Ok(alone(false, true));
    }
    Ok(Found {
        item: Trashed {
            id: id.to_owned(),
            place: RelPath::parse(&parts.join("/"))
                .ok()
                .filter(|place| place.parts().count() == parts.len()),
            folder,
            link,
            deleted,
        },
        path,
    })
}

/// Removes a link itself, a file, or a folder with everything in it. `remove_dir_all`
/// does not follow links inside (Rust docs). It does delete read-only files (seen with
/// Rust 1.99), so an item holding one is refused as a whole first: the attribute is
/// the user's own protection, and nothing of the item goes.
fn remove(path: &Path) -> Result<(), FsError> {
    let meta = fs::symlink_metadata(path)?;
    if holds_read_only(path)? {
        return Err(FsError::ReadOnly);
    }
    let removed = if meta.is_symlink() {
        // A junction or folder link goes with `remove_dir`, a file link with
        // `remove_file`; neither touches the target.
        fs::remove_dir(path).or_else(|_| fs::remove_file(path))
    } else if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    removed.map_err(not_writable)
}

/// Whether `path` or anything below it is a read-only file or folder. Links are not
/// followed: a link itself is removed, whatever its target is.
fn holds_read_only(path: &Path) -> Result<bool, FsError> {
    let mut pending = vec![path.to_path_buf()];
    while let Some(next) = pending.pop() {
        let meta = fs::symlink_metadata(&next)?;
        if meta.is_symlink() {
            continue;
        }
        if meta.permissions().readonly() {
            return Ok(true);
        }
        if meta.is_dir() {
            for entry in fs::read_dir(&next)? {
                pending.push(entry?.path());
            }
        }
    }
    Ok(false)
}

/// `plan.md` and 2 give `plan 2.md`; a folder or a name without an ending keeps its
/// whole name: `Ideas 2`.
pub(super) fn numbered(name: &str, folder: bool, number: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, ending)) if !folder && !stem.is_empty() => {
            format!("{stem} {number}.{ending}")
        }
        _ => format!("{name} {number}"),
    }
}

/// `20261217T165500Z` as `2026-12-17T16:55:00Z`; the stamp has been checked by `age`.
fn written(stamp: &str) -> String {
    format!(
        "{}-{}-{}T{}:{}:{}Z",
        &stamp[0..4],
        &stamp[4..6],
        &stamp[6..8],
        &stamp[9..11],
        &stamp[11..13],
        &stamp[13..15]
    )
}
