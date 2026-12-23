use std::{
    fs,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use serde_json::{Value, json};
use tempfile::TempDir;

use super::{
    provider::{LineKind, Written},
    writing::{Desk, Done, EDIT, MAX_TEXT, Prepared, WRITE, Why, Writer, tools},
};
use crate::storage::fs::{ProjectRoot, RelPath};
use crate::test_support::temp_dir;

#[derive(Default)]
struct Shared {
    blocked: Mutex<Vec<RelPath>>,
    /// A path, in lower case, with text in the editor that is not saved.
    unsaved: Mutex<Option<String>>,
    written: AtomicUsize,
}

struct TestDesk(Arc<Shared>);

impl Desk for TestDesk {
    fn blocked(&self) -> Option<Vec<RelPath>> {
        Some(self.0.blocked.lock().expect("blocked").clone())
    }

    fn while_saved(
        &self,
        place: &RelPath,
        work: &mut dyn FnMut() -> Result<(), Why>,
    ) -> Result<(), Why> {
        let unsaved = self.0.unsaved.lock().expect("unsaved").clone();
        if unsaved.is_some_and(|path| path == place.to_string().to_lowercase()) {
            return Err(Why::Unsaved);
        }
        work()
    }

    fn kept_in_use(&self) -> Vec<String> {
        Vec::new()
    }

    fn written(&self) {
        self.0.written.fetch_add(1, Ordering::SeqCst);
    }
}

struct Fixture {
    dir: TempDir,
    shared: Arc<Shared>,
    writer: Writer,
}

/// A project with Liurium's own folder, as an opened project has.
fn fixture() -> Fixture {
    let dir = temp_dir();
    fs::create_dir(dir.path().join(".liurium")).expect("own folder");
    fs::create_dir(dir.path().join("src")).expect("folder");
    fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").expect("file");
    without_own_folder(dir)
}

fn without_own_folder(dir: TempDir) -> Fixture {
    let shared = Arc::new(Shared::default());
    let root = ProjectRoot::open(dir.path()).expect("root");
    let writer = Writer::new(root, Box::new(TestDesk(shared.clone())));
    Fixture {
        dir,
        shared,
        writer,
    }
}

impl Fixture {
    fn path(&self, rel: &str) -> std::path::PathBuf {
        self.dir.path().join(rel)
    }

    fn text(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).expect("text")
    }

    fn prepare(&self, tool: &str, arguments: Value) -> Result<Prepared, Done> {
        self.writer.prepare(tool, arguments).expect("a tool")
    }

    fn ready(&self, tool: &str, arguments: Value) -> Prepared {
        match self.prepare(tool, arguments) {
            Ok(prepared) => prepared,
            Err(done) => panic!("not prepared: {done:?}"),
        }
    }

    fn refused(&self, tool: &str, arguments: Value) -> Done {
        match self.prepare(tool, arguments) {
            Ok(prepared) => panic!("prepared: {}", prepared.change.target),
            Err(done) => done,
        }
    }

    fn write(&self, path: &str, text: &str) -> Done {
        let prepared = self.ready(WRITE, json!({ "path": path, "text": text }));
        self.writer.apply(prepared)
    }

    fn edit(&self, path: &str, old: &str, new: &str) -> Done {
        let prepared = self.ready(EDIT, json!({ "path": path, "old": old, "new": new }));
        self.writer.apply(prepared)
    }

    fn kept(&self) -> usize {
        files_below(&self.path(".liurium/agent"))
    }

    fn trashed(&self) -> Vec<String> {
        let mut found = Vec::new();
        texts_below(&self.path(".liurium/trash"), &mut found);
        found
    }
}

fn files_below(folder: &Path) -> usize {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .map(|entry| entry.expect("entry").path())
        .map(|path| if path.is_dir() { files_below(&path) } else { 1 })
        .sum()
}

fn texts_below(folder: &Path, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            texts_below(&path, found);
        } else {
            found.push(fs::read_to_string(path).expect("text"));
        }
    }
}

#[test]
fn a_session_that_may_edit_gets_two_more_tools() {
    let names: Vec<String> = tools()
        .iter()
        .map(|tool| tool["name"].as_str().expect("name").to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "read_file",
            "list_folder",
            "search_text",
            "write_file",
            "edit_file"
        ]
    );
}

#[test]
fn a_new_file_is_shown_whole_and_written_only_after_the_yes() {
    let f = fixture();

    let prepared = f.ready(
        WRITE,
        json!({ "path": "notes\\todo.md", "text": "one\ntwo\n" }),
    );

    let change = &prepared.change;
    assert_eq!(change.target, "notes/todo.md");
    assert!(change.created && change.restorable && !change.sensitive);
    assert_eq!(change.hunks.len(), 1);
    let lines: Vec<_> = change.hunks[0]
        .lines
        .iter()
        .map(|line| (line.kind, line.text.as_str()))
        .collect();
    assert_eq!(lines, [(LineKind::Added, "one"), (LineKind::Added, "two")]);
    assert!(!f.path("notes").exists(), "nothing before the answer");

    let done = f.writer.apply(prepared);

    assert_eq!(done.written, Some(Written::Created));
    assert_eq!(
        done.answer,
        Ok(json!({ "path": "notes/todo.md", "written": "created" }).to_string())
    );
    assert_eq!(f.text("notes/todo.md"), "one\ntwo\n");
    assert_eq!(f.shared.written.load(Ordering::SeqCst), 1);
    let changed = f.writer.changed();
    assert_eq!(changed.len(), 1);
    assert!(changed[0].created && changed[0].restorable);
    // Nothing to keep: the file was not there.
    assert_eq!(f.kept(), 0);
}

#[test]
fn an_edit_keeps_the_files_bom_and_line_endings_and_shows_the_lines_around_it() {
    let f = fixture();
    fs::write(f.path("src/lib.rs"), "\u{feff}a\r\nb\r\nc\r\n").expect("file");

    let prepared = f.ready(
        EDIT,
        json!({ "path": "src/lib.rs", "old": "b\n", "new": "B\n" }),
    );
    let lines: Vec<_> = prepared.change.hunks[0]
        .lines
        .iter()
        .map(|line| (line.kind, line.text.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            (LineKind::Same, "a"),
            (LineKind::Removed, "b"),
            (LineKind::Added, "B"),
            (LineKind::Same, "c"),
        ]
    );
    let done = f.writer.apply(prepared);

    assert_eq!(done.written, Some(Written::Changed));
    assert_eq!(
        fs::read(f.path("src/lib.rs")).expect("bytes"),
        b"\xEF\xBB\xBFa\r\nB\r\nc\r\n"
    );
}

#[test]
fn a_whole_new_text_for_a_windows_file_keeps_its_line_endings() {
    let f = fixture();
    fs::write(f.path("a.txt"), "x\r\ny\r\n").expect("file");

    assert_eq!(f.write("a.txt", "x\nz\n").written, Some(Written::Changed));

    assert_eq!(f.text("a.txt"), "x\r\nz\r\n");
}

#[test]
fn in_a_file_with_mixed_line_endings_the_old_text_must_match_exactly() {
    let f = fixture();
    fs::write(f.path("a.txt"), "x\r\ny\nz\n").expect("file");

    let done = f.refused(EDIT, json!({ "path": "a.txt", "old": "x\ny", "new": "q" }));
    assert_eq!(done.written, Some(Written::Failed));

    assert_eq!(
        f.edit("a.txt", "x\r\ny", "q").written,
        Some(Written::Changed)
    );
    assert_eq!(f.text("a.txt"), "q\nz\n");
}

#[test]
fn the_old_text_of_an_edit_must_stand_there_exactly_once() {
    let f = fixture();
    fs::write(f.path("a.txt"), "same\nsame\n").expect("file");

    for old in ["missing", "same", ""] {
        let done = f.refused(EDIT, json!({ "path": "a.txt", "old": old, "new": "x" }));
        assert_eq!(done.written, Some(Written::Failed), "{old:?}");
        assert!(done.answer.is_err());
    }
    // An edit needs a file.
    let done = f.refused(EDIT, json!({ "path": "new.txt", "old": "a", "new": "b" }));
    assert_eq!(done.written, Some(Written::Failed));
    assert_eq!(f.text("a.txt"), "same\nsame\n");
}

#[test]
fn the_same_text_again_changes_nothing_and_asks_nothing() {
    let f = fixture();

    let done = f.refused(
        WRITE,
        json!({ "path": "src/main.rs", "text": "fn main() {}\n" }),
    );

    assert_eq!(done.written, None);
    assert_eq!(
        done.answer,
        Ok(json!({ "path": "src/main.rs", "written": "unchanged" }).to_string())
    );
}

#[test]
fn blocked_places_stay_blocked_for_writing() {
    let f = fixture();
    fs::create_dir(f.path("private")).expect("folder");
    *f.shared.blocked.lock().expect("blocked") = vec![RelPath::parse("private").expect("path")];

    for path in [
        ".env",
        "config/.env.local",
        "keys/server.pem",
        ".git/config",
        ".GIT/hooks/pre-commit",
        ".liurium/project.db",
        ".ssh/id_rsa",
        "private/diary.md",
        "PRIVATE/new.md",
        "../outside.txt",
        "C:/Windows/win.ini",
        "notes/con.md",
    ] {
        let done = f.refused(WRITE, json!({ "path": path, "text": "x" }));
        assert_eq!(done.written, Some(Written::Refused), "{path}");
        assert!(done.answer.is_err());
    }
    assert!(!f.path(".env").exists());
    assert!(!f.path("private/diary.md").exists());
}

#[test]
fn a_place_blocked_while_the_question_was_open_is_not_written() {
    let f = fixture();
    let prepared = f.ready(WRITE, json!({ "path": "src/new.rs", "text": "x" }));

    *f.shared.blocked.lock().expect("blocked") = vec![RelPath::parse("src").expect("path")];
    let done = f.writer.apply(prepared);

    assert_eq!(done.written, Some(Written::Refused));
    assert!(!f.path("src/new.rs").exists());
}

#[test]
fn files_that_run_or_configure_by_themselves_are_marked() {
    let f = fixture();
    for (path, sensitive) in [
        ("package.json", true),
        ("web/package.json", true),
        ("CLAUDE.md", true),
        ("docs/Agents.md", true),
        (".mcp.json", true),
        (".github/workflows/ci.yml", true),
        (".VSCode/settings.json", true),
        ("src-tauri/build.rs", true),
        (".envrc", true),
        ("src/build.rs.txt", false),
        ("notes/github.md", false),
        ("src/main.rs", false),
    ] {
        let prepared = f.ready(WRITE, json!({ "path": path, "text": "changed" }));
        assert_eq!(prepared.change.sensitive, sensitive, "{path}");
    }
}

#[test]
fn a_write_protected_file_is_refused_before_anybody_is_asked() {
    let f = fixture();
    let file = f.path("src/main.rs");
    let mut permissions = fs::metadata(&file).expect("meta").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions.clone()).expect("read-only");

    let done = f.refused(WRITE, json!({ "path": "src/main.rs", "text": "x" }));

    assert_eq!(done.written, Some(Written::Refused));
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&file, permissions).expect("writable again");
}

#[test]
fn a_file_with_unsaved_text_in_liurium_is_left_alone() {
    let f = fixture();
    *f.shared.unsaved.lock().expect("unsaved") = Some("src/main.rs".to_owned());

    let done = f.refused(WRITE, json!({ "path": "SRC/Main.rs", "text": "x" }));
    assert_eq!(done.written, Some(Written::Unsaved));

    // Also when the user starts writing while the question is open.
    *f.shared.unsaved.lock().expect("unsaved") = None;
    let prepared = f.ready(WRITE, json!({ "path": "src/main.rs", "text": "x" }));
    *f.shared.unsaved.lock().expect("unsaved") = Some("src/main.rs".to_owned());
    assert_eq!(f.writer.apply(prepared).written, Some(Written::Unsaved));
    assert_eq!(f.text("src/main.rs"), "fn main() {}\n");
    assert_eq!(f.kept(), 0);
}

#[test]
fn a_file_changed_between_question_and_yes_is_not_written() {
    let f = fixture();
    let prepared = f.ready(
        EDIT,
        json!({ "path": "src/main.rs", "old": "main", "new": "start" }),
    );

    fs::write(f.path("src/main.rs"), "fn main() { changed() }\n").expect("changed elsewhere");
    let done = f.writer.apply(prepared);

    assert_eq!(done.written, Some(Written::ChangedMeanwhile));
    assert!(done.answer.expect_err("refused").contains("Read it again"));
    assert_eq!(f.text("src/main.rs"), "fn main() { changed() }\n");
    assert_eq!(f.kept(), 0);
    assert!(f.writer.changed().is_empty());

    // A file made elsewhere in the meantime is not replaced either.
    let prepared = f.ready(WRITE, json!({ "path": "new.txt", "text": "mine" }));
    fs::write(f.path("new.txt"), "theirs").expect("made elsewhere");
    assert_eq!(
        f.writer.apply(prepared).written,
        Some(Written::ChangedMeanwhile)
    );
    assert_eq!(f.text("new.txt"), "theirs");
}

#[test]
fn the_old_text_is_kept_once_before_the_first_change_and_comes_back() {
    let f = fixture();

    assert_eq!(
        f.edit("src/main.rs", "main", "first").written,
        Some(Written::Changed)
    );
    assert_eq!(
        f.edit("src/main.rs", "first", "second").written,
        Some(Written::Changed)
    );

    assert_eq!(f.kept(), 1);
    let changed = f.writer.changed();
    assert_eq!(changed.len(), 1);
    assert!(!changed[0].created && changed[0].restorable);

    let restored = f.writer.restore(&changed[0].key).expect("restored");

    assert_eq!(restored, "src/main.rs");
    assert_eq!(f.text("src/main.rs"), "fn main() {}\n");
    assert_eq!(f.trashed(), ["fn second() {}\n"]);
    assert!(f.writer.changed().is_empty());
    assert!(matches!(
        f.writer.restore(&changed[0].key),
        Err(Why::NotChanged)
    ));
}

#[test]
fn a_file_the_session_made_goes_to_the_trash_when_restored() {
    let f = fixture();
    f.write("made.txt", "new");
    let key = f.writer.changed()[0].key.clone();

    f.writer.restore(&key).expect("restored");

    assert!(!f.path("made.txt").exists());
    assert_eq!(f.trashed(), ["new"]);
}

#[test]
fn restoring_waits_for_unsaved_text_and_brings_back_a_deleted_file() {
    let f = fixture();
    f.edit("src/main.rs", "main", "start");
    let key = f.writer.changed()[0].key.clone();

    *f.shared.unsaved.lock().expect("unsaved") = Some("src/main.rs".to_owned());
    assert!(matches!(f.writer.restore(&key), Err(Why::Unsaved)));
    assert_eq!(f.text("src/main.rs"), "fn start() {}\n");

    *f.shared.unsaved.lock().expect("unsaved") = None;
    fs::remove_file(f.path("src/main.rs")).expect("deleted elsewhere");
    f.writer.restore(&key).expect("restored");
    assert_eq!(f.text("src/main.rs"), "fn main() {}\n");
}

#[test]
fn without_room_for_a_copy_nothing_is_written() {
    let f = fixture();
    // Where the copies go is taken by a file.
    fs::write(f.path(".liurium/agent"), "in the way").expect("file");

    let prepared = f.ready(
        EDIT,
        json!({ "path": "src/main.rs", "old": "main", "new": "x" }),
    );
    assert!(prepared.change.restorable, "the question promised a copy");
    let done = f.writer.apply(prepared);

    assert_eq!(done.written, Some(Written::Failed));
    assert!(done.answer.expect_err("refused").contains("could not keep"));
    assert_eq!(f.text("src/main.rs"), "fn main() {}\n");
    assert!(f.writer.changed().is_empty());
}

#[test]
fn a_change_that_cannot_be_undone_says_so_before_and_after() {
    let dir = temp_dir();
    fs::write(dir.path().join("a.txt"), "old").expect("file");
    let f = without_own_folder(dir);

    let prepared = f.ready(WRITE, json!({ "path": "a.txt", "text": "new" }));
    assert!(!prepared.change.restorable);
    assert_eq!(f.writer.apply(prepared).written, Some(Written::Changed));

    assert_eq!(f.text("a.txt"), "new");
    let changed = f.writer.changed();
    assert!(!changed[0].restorable);
    assert!(matches!(
        f.writer.restore(&changed[0].key),
        Err(Why::KeptGone)
    ));
    assert_eq!(f.text("a.txt"), "new");
}

#[test]
fn texts_that_are_too_large_or_not_text_are_refused() {
    let f = fixture();
    let large = "x".repeat(MAX_TEXT + 1);
    let done = f.refused(WRITE, json!({ "path": "a.txt", "text": large }));
    assert_eq!(done.written, Some(Written::Failed));
    let done = f.refused(WRITE, json!({ "path": "a.txt", "text": "a\u{0}b" }));
    assert_eq!(done.written, Some(Written::Failed));

    fs::write(f.path("image.png"), [0x89, b'P', b'N', b'G', 0, 0xFF]).expect("file");
    let done = f.refused(WRITE, json!({ "path": "image.png", "text": "x" }));
    assert_eq!(done.written, Some(Written::Failed));
    assert!(done.answer.expect_err("refused").contains("UTF-8"));

    let done = f.refused(
        WRITE,
        json!({ "path": "a.txt", "text": "x", "mode": "append" }),
    );
    assert_eq!(done.written, Some(Written::Failed));
    assert!(f.writer.prepare("delete_file", json!({})).is_none());
}

#[test]
fn a_change_that_keeps_size_and_time_is_still_seen() {
    let f = fixture();
    let file = f.path("src/main.rs");
    let prepared = f.ready(
        EDIT,
        json!({ "path": "src/main.rs", "old": "main", "new": "start" }),
    );
    let modified = fs::metadata(&file).expect("meta").modified().expect("time");

    // The same number of bytes, and the old time put back, as a fast tool might leave it.
    fs::write(&file, "fn mine() {}\n").expect("changed elsewhere");
    fs::File::options()
        .write(true)
        .open(&file)
        .expect("open")
        .set_modified(modified)
        .expect("time back");
    let done = f.writer.apply(prepared);

    assert_eq!(done.written, Some(Written::ChangedMeanwhile));
    assert_eq!(f.text("src/main.rs"), "fn mine() {}\n");
}

#[test]
fn a_change_right_after_a_restore_is_kept_and_listed_again() {
    let f = fixture();
    f.edit("src/main.rs", "main", "first");
    let key = f.writer.changed()[0].key.clone();
    f.writer.restore(&key).expect("restored");

    f.edit("src/main.rs", "main", "again");

    assert_eq!(f.writer.changed().len(), 1);
    f.writer.restore(&key).expect("restored again");
    assert_eq!(f.text("src/main.rs"), "fn main() {}\n");
}
