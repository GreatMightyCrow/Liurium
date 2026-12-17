//! What agents outside Liurium and the user write to each other, and the list of what
//! agents changed (M5-014, ADR-0026), in `project.db`. Posts are never changed or
//! removed. Who wrote one is decided here and never read from its text. The file can
//! come from anywhere, so what is read is cut to the same limits as what is written.
//! No text of a post is ever logged.

use std::{error::Error, fmt};

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

use super::{
    Project, ProjectError,
    tasks::{MAX_TITLE_CHARS, TaskError, now_ms, optional_text, text},
};
use crate::storage::fs::KeptText;

pub const MAX_POST_BYTES: usize = 64 * 1024;
/// Agents stop here; the user can always write.
pub const MAX_POSTS: i64 = 10_000;
const MAX_WRITER_CHARS: usize = 80;
/// Older entries of the list of changes are dropped.
const MAX_CHANGES: i64 = 1000;
const MAX_COLUMN_NAME_CHARS: usize = 200;
/// Agents named with a thread.
const THREAD_AGENTS: usize = 8;

/// When the thread of each task began: with its first post or when it was first taken.
const STARTED: &str = "
    began AS (SELECT task_id, min(id) AS first, max(id) AS last, count(*) AS posts
              FROM posts WHERE task_id IS NOT NULL GROUP BY task_id),
    started AS (SELECT task_id, min(at_ms) AS at_ms FROM (
                    SELECT began.task_id, posts.at_ms
                    FROM began JOIN posts ON posts.id = began.first
                    UNION ALL
                    SELECT task_id, at_ms FROM agent_changes
                    WHERE what = 'took' AND task_id IS NOT NULL)
                GROUP BY task_id)";

#[derive(Debug)]
pub enum PostError {
    Project(ProjectError),
    /// It names a task that is not there.
    NoTask,
    /// Empty, too long, or with control characters.
    Invalid,
    Full,
}

impl fmt::Display for PostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project(error) => write!(f, "{error}"),
            Self::NoTask => write!(f, "no such task"),
            Self::Invalid => write!(f, "the post is empty, too long, or has control characters"),
            Self::Full => write!(f, "the limit for posts is reached"),
        }
    }
}

impl Error for PostError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Project(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for PostError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Project(error.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "PostKind.ts"))]
pub enum PostKind {
    Comment,
    Review,
    Handover,
}

impl PostKind {
    fn stored(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::Review => "review",
            Self::Handover => "handover",
        }
    }

    fn from_stored(stored: &str) -> Self {
        match stored {
            "review" => Self::Review,
            "handover" => Self::Handover,
            _ => Self::Comment,
        }
    }
}

/// Who wrote a post, as far as this computer can tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "PostAuthor.ts"))]
pub enum PostAuthor {
    /// The user, on Liurium's own page on this computer. No agent can set this, and no
    /// project from elsewhere can bring it.
    You,
    /// The file says a user, but not one of this computer.
    OtherUser,
    Agent,
}

/// Who is writing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writer<'a> {
    /// With the project's key from `app.db` (`projects::user_key`).
    User(&'a str),
    Agent(&'a str),
}

/// A task as a post or a change names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "TaskName.ts"))]
pub struct TaskName {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "Post.ts"))]
pub struct Post {
    /// Grows with every post.
    #[cfg_attr(test, ts(type = "number"))]
    pub id: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub at_ms: i64,
    pub author: PostAuthor,
    /// The agent's name; empty for a user. Untrusted text, as `text` is.
    pub writer: String,
    pub kind: PostKind,
    pub text: String,
    pub task: Option<TaskName>,
}

/// What an agent did to tasks, columns and notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "ChangeKind.ts"))]
pub enum ChangeKind {
    Added,
    Changed,
    Moved,
    Trashed,
    Restored,
    Took,
    GaveBack,
    ColumnAdded,
    ColumnRenamed,
    ColumnMoved,
    ColumnDeleted,
    NoteAdded,
    NoteChanged,
    NoteMoved,
    NoteTrashed,
}

impl ChangeKind {
    const ALL: [Self; 15] = [
        Self::Added,
        Self::Changed,
        Self::Moved,
        Self::Trashed,
        Self::Restored,
        Self::Took,
        Self::GaveBack,
        Self::ColumnAdded,
        Self::ColumnRenamed,
        Self::ColumnMoved,
        Self::ColumnDeleted,
        Self::NoteAdded,
        Self::NoteChanged,
        Self::NoteMoved,
        Self::NoteTrashed,
    ];

    fn stored(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Moved => "moved",
            Self::Trashed => "trashed",
            Self::Restored => "restored",
            Self::Took => "took",
            Self::GaveBack => "gaveBack",
            Self::ColumnAdded => "columnAdded",
            Self::ColumnRenamed => "columnRenamed",
            Self::ColumnMoved => "columnMoved",
            Self::ColumnDeleted => "columnDeleted",
            Self::NoteAdded => "noteAdded",
            Self::NoteChanged => "noteChanged",
            Self::NoteMoved => "noteMoved",
            Self::NoteTrashed => "noteTrashed",
        }
    }

    fn from_stored(stored: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.stored() == stored)
    }
}

/// One line of the list, before it has a time and a writer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub what: ChangeKind,
    pub task: Option<String>,
    /// The task's title, the column's name or the note's path.
    pub subject: String,
    /// The column a task went to, a column's new name, or a note's new path.
    pub target: Option<String>,
    /// The note's text from before (M5-015).
    pub kept: Option<KeptText>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "AgentChange.ts"))]
pub struct AgentChange {
    #[cfg_attr(test, ts(type = "number"))]
    pub id: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub at_ms: i64,
    /// Untrusted text, as `subject` and `target` are.
    pub agent: String,
    pub what: ChangeKind,
    pub task: Option<String>,
    pub subject: String,
    pub target: Option<String>,
    /// The note's text from before is still kept, so the user can have it back (M5-015).
    pub can_restore: bool,
}

/// A task's part of the conversation. It comes from what was written and done and is
/// not stored itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export_to = "Thread.ts"))]
pub struct Thread {
    /// With its title of today, if the task is still there.
    pub task: TaskName,
    /// The name of the column it is in; `None` once it is deleted for good.
    pub column: Option<String>,
    pub in_trash: bool,
    /// Agents that wrote in it or took the task, in that order; untrusted text.
    pub agents: Vec<String>,
    #[cfg_attr(test, ts(type = "number"))]
    pub posts: i64,
    #[cfg_attr(test, ts(type = "number"))]
    pub started_ms: i64,
    /// Of its last post or change.
    #[cfg_attr(test, ts(type = "number"))]
    pub last_ms: i64,
}

/// What posts and changes are about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About<'a> {
    Anything,
    /// The chat for everyone: posts without a task, and changes from before their task
    /// had a thread.
    NoThread,
    Task(&'a str),
}

impl<'a> About<'a> {
    fn task(self) -> Option<&'a str> {
        match self {
            Self::Task(id) => Some(id),
            _ => None,
        }
    }
}

/// Which posts to read, always in the order they were written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Newest,
    /// The newest of those before this one.
    Before(i64),
    /// The oldest of those after this one.
    After(i64),
}

fn has_posts(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'posts')",
        [],
        |row| row.get(0),
    )
}

/// A write-protected project at an older version has no kept texts (M5-015).
fn has_kept(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_table_info('agent_changes') WHERE name = 'kept')",
        [],
        |row| row.get(0),
    )
}

fn post(row: &Row<'_>, key: Option<&str>) -> rusqlite::Result<Post> {
    let author = match optional_text(row, 2)? {
        None => PostAuthor::Agent,
        Some(found) if key == Some(found.as_str()) => PostAuthor::You,
        Some(_) => PostAuthor::OtherUser,
    };
    let id = optional_text(row, 6)?;
    let title = optional_text(row, 7)?;
    Ok(Post {
        id: row.get(0)?,
        at_ms: row.get(1)?,
        author,
        writer: match author {
            PostAuthor::Agent => text(row, 3)?,
            _ => String::new(),
        },
        kind: PostKind::from_stored(&text(row, 4)?),
        text: text(row, 5)?,
        task: id.map(|id| TaskName {
            id,
            title: title.unwrap_or_default(),
        }),
    })
}

/// A task's title now, also from the trash.
fn title_of(conn: &Connection, task: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        &format!("SELECT substr(title, 1, {MAX_TITLE_CHARS}) FROM tasks WHERE id = ?1"),
        [task],
        |row| text(row, 0),
    )
    .optional()
}

fn record(conn: &Connection, agent: &str, change: &Change) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO agent_changes (at_ms, agent, what, task_id, subject, target, kept)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            now_ms(),
            agent,
            change.what.stored(),
            change.task,
            change.subject,
            change.target,
            change.kept.as_ref().map(KeptText::stored),
        ],
    )?;
    conn.execute(
        "DELETE FROM agent_changes WHERE id <= ?1",
        [conn.last_insert_rowid() - MAX_CHANGES],
    )?;
    Ok(())
}

impl Project {
    /// Adds a post. Only the page may write as the user.
    pub fn write_post(
        &self,
        writer: Writer<'_>,
        kind: PostKind,
        text: &str,
        task: Option<&str>,
    ) -> Result<Post, PostError> {
        let text = text.trim();
        let fits = !text.is_empty()
            && text.len() <= MAX_POST_BYTES
            && !text
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'));
        if !fits {
            return Err(PostError::Invalid);
        }
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        let (author, key, name) = match writer {
            Writer::User(key) => (PostAuthor::You, Some(key), ""),
            Writer::Agent(name) => (PostAuthor::Agent, None, name),
        };
        if author == PostAuthor::Agent {
            let total: i64 =
                transaction.query_row("SELECT count(*) FROM posts", [], |row| row.get(0))?;
            if total >= MAX_POSTS {
                return Err(PostError::Full);
            }
        }
        let task = match task {
            Some(id) => Some(TaskName {
                id: id.to_owned(),
                title: title_of(&transaction, id)?.ok_or(PostError::NoTask)?,
            }),
            None => None,
        };
        let at_ms = now_ms();
        transaction.execute(
            "INSERT INTO posts (at_ms, user_key, writer, kind, text, task_id, task_title)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                at_ms,
                key,
                name,
                kind.stored(),
                text,
                task.as_ref().map(|task| &task.id),
                task.as_ref().map(|task| &task.title),
            ],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.commit()?;
        Ok(Post {
            id,
            at_ms,
            author,
            writer: name.to_owned(),
            kind,
            text: text.to_owned(),
            task,
        })
    }

    /// At most `most` posts about this, and whether there are more on that side. `key` is the project's on this computer, if the user wrote here already. A
    /// write-protected project at an older version has none.
    pub fn posts(
        &self,
        part: Part,
        about: About<'_>,
        most: usize,
        key: Option<&str>,
    ) -> Result<(Vec<Post>, bool), PostError> {
        if !has_posts(&self.connection)? {
            return Ok((Vec::new(), false));
        }
        let (after, before, order) = match part {
            Part::Newest => (i64::MIN, i64::MAX, "DESC"),
            Part::Before(id) => (i64::MIN, id, "DESC"),
            Part::After(id) => (id, i64::MAX, "ASC"),
        };
        let wanted = match about {
            About::Anything => "?3 IS NULL",
            About::NoThread => "?3 IS NULL AND task_id IS NULL",
            About::Task(_) => "task_id = ?3",
        };
        let mut statement = self.connection.prepare(&format!(
            "SELECT id, at_ms, user_key, substr(writer, 1, {MAX_WRITER_CHARS}), kind,
                    substr(text, 1, {MAX_POST_BYTES}), task_id,
                    substr(task_title, 1, {MAX_TITLE_CHARS})
             FROM posts
             WHERE id > ?1 AND id < ?2 AND {wanted}
             ORDER BY id {order} LIMIT ?4"
        ))?;
        let limit = i64::try_from(most).unwrap_or(i64::MAX - 1) + 1;
        let mut posts = statement
            .query_map(params![after, before, about.task(), limit], |row| {
                post(row, key)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let more = posts.len() > most;
        posts.truncate(most);
        if order == "DESC" {
            posts.reverse();
        }
        Ok((posts, more))
    }

    /// The threads something happened in last, newest first.
    pub fn threads(&self, most: usize) -> Result<Vec<Thread>, PostError> {
        if !has_posts(&self.connection)? {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare(&format!(
            "WITH {STARTED},
                 done AS (SELECT task_id, max(id) AS last, max(at_ms) AS at_ms
                          FROM agent_changes WHERE task_id IS NOT NULL GROUP BY task_id)
             SELECT started.task_id,
                    substr(coalesce(tasks.title, newest.task_title, line.subject, ''), 1,
                           {MAX_TITLE_CHARS}),
                    substr(task_columns.name, 1, {MAX_COLUMN_NAME_CHARS}),
                    tasks.trashed_ms IS NOT NULL,
                    coalesce(began.posts, 0),
                    started.at_ms,
                    max(started.at_ms, coalesce(newest.at_ms, 0), coalesce(done.at_ms, 0)) AS last
             FROM started
             LEFT JOIN began ON began.task_id = started.task_id
             LEFT JOIN posts AS newest ON newest.id = began.last
             LEFT JOIN done ON done.task_id = started.task_id
             LEFT JOIN agent_changes AS line ON line.id = done.last
             LEFT JOIN tasks ON tasks.id = started.task_id
             LEFT JOIN task_columns ON task_columns.id = tasks.column_id
             ORDER BY last DESC, started.task_id LIMIT ?1"
        ))?;
        let mut threads = statement
            .query_map([i64::try_from(most).unwrap_or(i64::MAX)], |row| {
                Ok(Thread {
                    task: TaskName {
                        id: text(row, 0)?,
                        title: text(row, 1)?,
                    },
                    column: optional_text(row, 2)?,
                    in_trash: row.get(3)?,
                    agents: Vec::new(),
                    posts: row.get(4)?,
                    started_ms: row.get(5)?,
                    last_ms: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut agents = self.connection.prepare(&format!(
            "SELECT name FROM (
                 SELECT substr(writer, 1, {MAX_WRITER_CHARS}) AS name, at_ms
                 FROM posts WHERE task_id = ?1 AND user_key IS NULL
                 UNION ALL
                 SELECT substr(agent, 1, {MAX_WRITER_CHARS}), at_ms
                 FROM agent_changes WHERE task_id = ?1 AND what = 'took')
             GROUP BY name ORDER BY min(at_ms), name LIMIT {THREAD_AGENTS}"
        ))?;
        for thread in &mut threads {
            thread.agents = agents
                .query_map([&thread.task.id], |row| text(row, 0))?
                .collect::<Result<_, _>>()?;
        }
        Ok(threads)
    }

    /// What agents changed, newest first.
    pub fn agent_changes(
        &self,
        about: About<'_>,
        most: usize,
    ) -> Result<Vec<AgentChange>, PostError> {
        if !has_posts(&self.connection)? {
            return Ok(Vec::new());
        }
        let wanted = match about {
            About::Anything => "?2 IS NULL",
            About::NoThread => {
                "?2 IS NULL AND NOT EXISTS (
                     SELECT 1 FROM started
                     WHERE started.task_id = agent_changes.task_id
                       AND started.at_ms <= agent_changes.at_ms)"
            }
            About::Task(_) => "task_id = ?2",
        };
        let kept = if has_kept(&self.connection)? {
            "kept"
        } else {
            "NULL"
        };
        let mut statement = self.connection.prepare(&format!(
            "WITH {STARTED}
             SELECT id, at_ms, substr(agent, 1, {MAX_WRITER_CHARS}), what, task_id,
                    substr(subject, 1, {MAX_TITLE_CHARS}), substr(target, 1, {MAX_TITLE_CHARS}),
                    {kept}
             FROM agent_changes WHERE {wanted} ORDER BY id DESC LIMIT ?1"
        ))?;
        let limit = i64::try_from(most).unwrap_or(i64::MAX);
        let mut rows = statement.query(params![limit, about.task()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            // The file can come from anywhere; an unknown word is no line.
            if let Some(what) = ChangeKind::from_stored(&text(row, 3)?) {
                let kept = optional_text(row, 7)?.and_then(|kept| KeptText::parse(&kept));
                found.push(AgentChange {
                    id: row.get(0)?,
                    at_ms: row.get(1)?,
                    agent: text(row, 2)?,
                    what,
                    task: optional_text(row, 4)?,
                    subject: text(row, 5)?,
                    target: optional_text(row, 6)?,
                    can_restore: kept.is_some_and(|kept| self.root.has_kept(&kept)),
                });
            }
        }
        Ok(found)
    }

    /// Runs an agent's change and writes it into the list, both or neither.
    pub fn by_agent<T>(
        &self,
        agent: &str,
        work: impl FnOnce(&Self) -> Result<(T, Change), TaskError>,
    ) -> Result<T, TaskError> {
        // Dropped on an error, which rolls everything back.
        let transaction =
            Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate)?;
        let (done, change) = work(self)?;
        record(&transaction, agent, &change)?;
        transaction.commit()?;
        Ok(done)
    }

    /// The same for a change outside `project.db`, such as a note's file: the line comes
    /// first, so nothing happens that could not be written down, and goes again when
    /// the change fails.
    pub fn by_agent_outside<T, E: From<PostError>>(
        &self,
        agent: &str,
        change: &Change,
        act: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let begin = Transaction::new_unchecked(&self.connection, TransactionBehavior::Immediate);
        let transaction = begin.map_err(PostError::from)?;
        record(&transaction, agent, change).map_err(PostError::from)?;
        let done = act()?;
        transaction.commit().map_err(PostError::from)?;
        Ok(done)
    }

    /// The note of a change, with its whole path, and where its old text is kept.
    pub fn kept_note(&self, change: i64) -> Result<Option<(String, KeptText)>, PostError> {
        let found = self
            .connection
            .query_row(
                "SELECT subject, kept FROM agent_changes
                 WHERE id = ?1 AND what IN ('noteChanged', 'noteTrashed') AND kept IS NOT NULL",
                [change],
                |row| Ok((text(row, 0)?, text(row, 1)?)),
            )
            .optional()?;
        Ok(found.and_then(|(path, kept)| Some((path, KeptText::parse(&kept)?))))
    }
}
