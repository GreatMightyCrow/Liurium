//! What the user chose for agents' sessions (M5-007): the program file, for the whole
//! app, and what a project keeps from them. Both in `app.db`, out of a project's reach.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

use crate::storage::{
    db::DbError,
    fs::{FsError, RelPath},
};

/// Its place in the `settings` table. Not part of `Settings`, which the page sends
/// whole: the page never names a program.
const PROGRAM: &str = "claudeProgram";

/// More would be a list nobody reads.
pub const MAX_BLOCKED: usize = 200;

/// The program file the user picked; `None` for the usual place.
pub fn program(app: &Connection) -> Result<Option<PathBuf>, DbError> {
    let stored: Option<String> = app
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [PROGRAM],
            |row| row.get(0),
        )
        .optional()?;
    // A value that cannot be read counts as none; nothing is started from it.
    Ok(stored.and_then(|text| serde_json::from_str(&text).ok()))
}

pub fn set_program(app: &Connection, program: Option<&Path>) -> Result<(), DbError> {
    let Some(program) = program else {
        app.execute("DELETE FROM settings WHERE key = ?1", [PROGRAM])?;
        return Ok(());
    };
    let value = serde_json::to_string(program).map_err(std::io::Error::other)?;
    app.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![PROGRAM, value],
    )?;
    Ok(())
}

/// Sorted by path. An entry that is no path any more is an error: leaving it out would
/// open what the user wanted closed.
pub fn blocked(app: &Connection, project: &str) -> Result<Vec<RelPath>, BlockError> {
    let mut asked =
        app.prepare("SELECT path FROM agent_blocked WHERE project = ?1 ORDER BY path")?;
    let paths = asked
        .query_map([project], |row| row.get::<_, String>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(paths
        .iter()
        .map(|path| RelPath::parse(path))
        .collect::<Result<_, _>>()?)
}

#[derive(Debug)]
pub enum BlockError {
    Db(DbError),
    Path(FsError),
    TooMany,
}

impl From<rusqlite::Error> for BlockError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Db(error.into())
    }
}

impl From<FsError> for BlockError {
    fn from(error: FsError) -> Self {
        Self::Path(error)
    }
}

pub fn block(app: &Connection, project: &str, path: &RelPath) -> Result<(), BlockError> {
    if blocked(app, project)?.len() >= MAX_BLOCKED {
        return Err(BlockError::TooMany);
    }
    app.execute(
        "INSERT INTO agent_blocked (project, path) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
        params![project, path.to_string()],
    )?;
    Ok(())
}

pub fn unblock(app: &Connection, project: &str, path: &RelPath) -> Result<(), BlockError> {
    app.execute(
        "DELETE FROM agent_blocked WHERE project = ?1 AND path = ?2",
        params![project, path.to_string()],
    )?;
    Ok(())
}

/// A copied project that gets its own id keeps the same things private.
pub fn copy_blocked(app: &Connection, from: &str, to: &str) -> Result<(), DbError> {
    app.execute(
        "INSERT INTO agent_blocked (project, path)
         SELECT ?2, path FROM agent_blocked WHERE project = ?1 ON CONFLICT DO NOTHING",
        [from, to],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        storage::db::{APP_DB, Kind, OpenMode, open},
        test_support::{current, liurium_database, temp_dir},
    };

    fn paths(app: &Connection, project: &str) -> Vec<String> {
        blocked(app, project)
            .expect("list")
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn rel(text: &str) -> RelPath {
        RelPath::parse(text).expect("path")
    }

    #[test]
    fn blocked_paths_belong_to_one_project_and_go_with_its_copy() {
        let dir = temp_dir();
        let app = liurium_database(&dir.path().join(APP_DB), Kind::App, current(Kind::App));
        for path in ["Private", "a/b.md", "Private"] {
            block(&app, "one", &rel(path)).expect("blocked");
        }
        assert_eq!(paths(&app, "one"), ["Private", "a/b.md"]);
        assert!(paths(&app, "two").is_empty());

        copy_blocked(&app, "one", "two").expect("copied");
        unblock(&app, "one", &rel("Private")).expect("unblocked");

        assert_eq!(paths(&app, "one"), ["a/b.md"]);
        assert_eq!(paths(&app, "two"), ["Private", "a/b.md"]);
    }

    #[test]
    fn an_entry_that_is_no_path_is_an_error_and_not_left_out() {
        let dir = temp_dir();
        let app = liurium_database(&dir.path().join(APP_DB), Kind::App, current(Kind::App));
        app.execute(
            "INSERT INTO agent_blocked (project, path) VALUES ('one', '../x')",
            [],
        )
        .expect("row");
        assert!(matches!(blocked(&app, "one"), Err(BlockError::Path(_))));
    }

    #[test]
    fn the_list_has_an_end() {
        let dir = temp_dir();
        let app = liurium_database(&dir.path().join(APP_DB), Kind::App, current(Kind::App));
        for number in 0..MAX_BLOCKED {
            block(&app, "one", &rel(&format!("{number}.md"))).expect("blocked");
        }
        assert!(matches!(
            block(&app, "one", &rel("more.md")),
            Err(BlockError::TooMany)
        ));
    }

    #[test]
    fn the_program_is_kept_and_forgotten_and_nonsense_counts_as_none() {
        let dir = temp_dir();
        let app = liurium_database(&dir.path().join(APP_DB), Kind::App, current(Kind::App));
        assert_eq!(program(&app).expect("read"), None);
        let exe = PathBuf::from(r"C:\Tools\claude.exe");
        set_program(&app, Some(&exe)).expect("kept");
        assert_eq!(program(&app).expect("read"), Some(exe));
        set_program(&app, None).expect("forgotten");
        assert_eq!(program(&app).expect("read"), None);
        app.execute(
            "INSERT INTO settings (key, value) VALUES (?1, '7')",
            [PROGRAM],
        )
        .expect("row");
        assert_eq!(program(&app).expect("read"), None);
    }

    #[test]
    fn an_app_database_from_before_gets_the_table_and_keeps_its_projects() {
        let dir = temp_dir();
        let path = dir.path().join(APP_DB);
        let old = liurium_database(&path, Kind::App, 4);
        old.execute(
            "INSERT INTO projects (id, path, name) VALUES ('one', 'C:\\one', 'One')",
            [],
        )
        .expect("project");
        drop(old);

        let app = open(&path, Kind::App, OpenMode::Existing).expect("migrated");

        assert!(paths(&app, "one").is_empty());
        let count: i64 = app
            .query_row("SELECT count(*) FROM projects", [], |row| row.get(0))
            .expect("count");
        assert_eq!(count, 1);
    }
}
