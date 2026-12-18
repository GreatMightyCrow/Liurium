//! The trash in real temp folders (M5-018): what Liurium put there, what a copied
//! project may bring, and that deleting for good never reaches outside the trash.
//! Junction tests run everywhere.

use std::fs;

use tempfile::TempDir;

use super::trash::numbered;
use super::*;
use crate::test_support::{TreeSnapshot, junction, read_only, temp_dir};

struct Fixture {
    _dir: TempDir,
    project: PathBuf,
    outside: PathBuf,
    root: ProjectRoot,
}

fn fixture() -> Fixture {
    let dir = temp_dir();
    let project = dir.path().join("project");
    let outside = dir.path().join("outside");
    fs::create_dir_all(project.join(LIURIUM_DIR)).expect("project");
    fs::create_dir(&outside).expect("outside");
    fs::write(outside.join("keep.md"), "outside").expect("outside file");
    let root = ProjectRoot::open(&project).expect("root");
    Fixture {
        _dir: dir,
        project,
        outside,
        root,
    }
}

impl Fixture {
    fn file(&self, rel: &str, text: &str) {
        let path = self.project.join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("folders");
        fs::write(path, text).expect("file");
    }

    fn text(&self, rel: &str) -> String {
        fs::read_to_string(self.project.join(rel)).expect("file")
    }

    fn trash(&self) -> PathBuf {
        self.project.join(LIURIUM_DIR).join(TRASH_DIR)
    }

    /// A file inside the trash, made by hand as a copied project could bring it.
    fn in_trash(&self, rel: &str, text: &str) {
        let path = self.trash().join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("folders");
        fs::write(path, text).expect("file");
    }

    fn list(&self) -> Vec<Trashed> {
        self.root.trashed(1000).expect("list").items
    }

    fn only(&self) -> Trashed {
        let mut items = self.list();
        assert_eq!(items.len(), 1, "{items:?}");
        items.remove(0)
    }

    fn outside_kept(&self) {
        assert_eq!(
            fs::read_to_string(self.outside.join("keep.md")).expect("outside file"),
            "outside"
        );
    }
}

fn rel(text: &str) -> RelPath {
    RelPath::parse(text).expect("path")
}

#[test]
fn a_project_without_a_trash_lists_nothing() {
    let f = fixture();
    let list = f.root.trashed(1000).expect("list");
    assert!(list.items.is_empty());
    assert_eq!(list.total, 0);
    assert_eq!(f.root.empty_trash().expect("emptied"), Emptied::default());
    assert!(matches!(
        f.root.delete_trashed("20261217T165500Z"),
        Err(FsError::NotFound)
    ));
}

#[test]
fn a_trashed_note_shows_with_its_place_and_comes_back() {
    let f = fixture();
    f.file("Ideas/plan.md", "the plan");
    f.file("Ideas/other.md", "stays");
    f.root.trash(&rel("Ideas/plan.md")).expect("trashed");

    let item = f.only();
    assert_eq!(item.name(), "plan.md");
    assert_eq!(item.place, Some(rel("Ideas/plan.md")));
    assert!(!item.folder);
    assert!(item.restorable());
    let deleted = item.deleted.clone().expect("time");
    assert_eq!(deleted.len(), "2026-12-17T16:55:00Z".len());
    assert!(deleted.ends_with('Z') && deleted.as_bytes()[10] == b'T');

    f.root
        .restore(&item.id, &rel("Ideas/plan.md"))
        .expect("restored");
    assert_eq!(f.text("Ideas/plan.md"), "the plan");
    // The delete's folders went with it; the trash itself stays.
    assert!(f.list().is_empty());
    assert!(f.trash().is_dir());
}

#[test]
fn a_trashed_folder_is_one_item_and_its_parents_come_back_with_it() {
    let f = fixture();
    f.file("Work/Ideas/a.md", "a");
    f.file("Work/Ideas/Sub/b.md", "b");
    f.root.trash(&rel("Work/Ideas")).expect("trashed");
    fs::remove_dir(f.project.join("Work")).expect("parent gone");

    let item = f.only();
    assert_eq!(item.name(), "Ideas");
    assert_eq!(item.place, Some(rel("Work/Ideas")));
    assert!(item.folder);

    f.root
        .restore(&item.id, &rel("Work/Ideas"))
        .expect("restored");
    assert_eq!(f.text("Work/Ideas/a.md"), "a");
    assert_eq!(f.text("Work/Ideas/Sub/b.md"), "b");
    assert!(f.list().is_empty());
}

#[test]
fn an_empty_folder_and_a_note_at_the_top_are_items_too() {
    let f = fixture();
    fs::create_dir_all(f.project.join("Empty")).expect("folder");
    f.file("top.md", "top");
    f.root.trash(&rel("Empty")).expect("trashed");
    f.root.trash(&rel("top.md")).expect("trashed");

    let mut names: Vec<_> = f
        .list()
        .iter()
        .map(|item| (item.name().to_owned(), item.folder, item.restorable()))
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            ("Empty".to_owned(), true, true),
            ("top.md".to_owned(), false, true)
        ]
    );
}

#[test]
fn a_text_an_agent_change_replaced_shows_like_a_trashed_note() {
    let f = fixture();
    f.root
        .trash_text(&rel("Notes/plan.md"), b"old text")
        .expect("kept");
    let item = f.only();
    assert_eq!(item.place, Some(rel("Notes/plan.md")));
    f.root
        .restore(&item.id, &rel("Notes/plan.md"))
        .expect("restored");
    assert_eq!(f.text("Notes/plan.md"), "old text");
}

#[test]
fn a_taken_place_is_never_replaced_and_a_free_name_is_proposed() {
    let f = fixture();
    f.file("plan.md", "old");
    f.root.trash(&rel("plan.md")).expect("trashed");
    f.file("plan.md", "new");
    f.file("plan 2.md", "also taken");
    let item = f.only();

    let before = TreeSnapshot::of(&f.project);
    assert!(matches!(
        f.root.restore(&item.id, &rel("plan.md")),
        Err(FsError::AlreadyExists)
    ));
    assert_eq!(TreeSnapshot::of(&f.project), before);

    let free = f.root.free_name(&rel("plan.md"), false).expect("free");
    assert_eq!(free, rel("plan 3.md"));
    f.root.restore(&item.id, &free).expect("restored");
    assert_eq!(f.text("plan.md"), "new");
    assert_eq!(f.text("plan 3.md"), "old");
}

#[test]
fn free_names_number_notes_before_their_ending_and_folders_at_the_end() {
    assert_eq!(numbered("plan.md", false, 2), "plan 2.md");
    assert_eq!(numbered("v1.2", true, 2), "v1.2 2");
    assert_eq!(numbered("README", false, 3), "README 3");
    assert_eq!(numbered(".hidden", false, 2), ".hidden 2");
}

#[test]
fn a_restore_into_liurium_or_through_a_link_outside_is_refused() {
    let f = fixture();
    f.file("plan.md", "the plan");
    f.root.trash(&rel("plan.md")).expect("trashed");
    let item = f.only();
    junction(&f.project.join("Out"), &f.outside);

    assert!(matches!(
        f.root.restore(&item.id, &rel(".liurium/plan.md")),
        Err(FsError::Protected)
    ));
    assert!(matches!(
        f.root.restore(&item.id, &rel("Out/plan.md")),
        Err(FsError::OutsideRoot)
    ));
    assert!(!f.outside.join("plan.md").exists());
    assert_eq!(f.list().len(), 1);
}

#[test]
fn items_are_named_by_one_plain_name() {
    let f = fixture();
    f.in_trash("20261217T165500Z/plan.md", "x");
    for id in [
        "",
        "..",
        ".",
        "a/b",
        "20261217T165500Z/plan.md",
        "..\\project",
    ] {
        assert!(f.root.delete_trashed(id).is_err(), "{id}");
        assert!(f.root.trashed_item(id).is_err(), "{id}");
    }
    assert_eq!(f.list().len(), 1);
}

#[test]
fn newest_come_first_and_names_without_a_time_last() {
    let f = fixture();
    f.in_trash("20261201T100000Z/a.md", "a");
    f.in_trash("20261217T100000Z/b.md", "b");
    f.in_trash("20261217T100000Z-2/c.md", "c");
    f.in_trash("zz/d.md", "d");
    f.in_trash("odd/e.md", "e");
    let ids: Vec<_> = f.list().into_iter().map(|item| item.id).collect();
    assert_eq!(
        ids,
        [
            "20261217T100000Z-2",
            "20261217T100000Z",
            "20261201T100000Z",
            "odd",
            "zz"
        ]
    );
    let odd = f.root.trashed_item("odd").expect("item");
    assert_eq!(odd.deleted, None);
    assert_eq!(odd.place, Some(rel("e.md")));

    let few = f.root.trashed(2).expect("list");
    assert_eq!(few.items.len(), 2);
    assert_eq!(few.total, 5);
}

#[test]
fn what_liurium_did_not_put_there_shows_but_cannot_always_come_back() {
    let f = fixture();
    // A loose file, a delete holding two things, an empty delete.
    f.in_trash("loose.md", "loose");
    f.in_trash("20261217T100000Z/one.md", "1");
    f.in_trash("20261217T100000Z/two.md", "2");
    fs::create_dir_all(f.trash().join("20261217T110000Z")).expect("empty");

    let loose = f.root.trashed_item("loose.md").expect("loose");
    assert_eq!(loose.place, Some(rel("loose.md")));
    assert!(loose.restorable());
    for id in ["20261217T100000Z", "20261217T110000Z"] {
        let item = f.root.trashed_item(id).expect("item");
        assert!(item.folder && !item.restorable(), "{item:?}");
        assert_eq!(item.name(), id);
        assert!(matches!(
            f.root.restore(id, &rel("x")),
            Err(FsError::WrongKind)
        ));
    }
    assert_eq!(f.list().len(), 3);
}

#[test]
fn links_in_the_trash_are_listed_never_followed_and_never_put_back() {
    let f = fixture();
    // A junction as a whole delete, and one as the item inside a delete.
    fs::create_dir_all(f.trash()).expect("trash");
    junction(&f.trash().join("20261217T100000Z"), &f.outside);
    fs::create_dir_all(f.trash().join("20261217T110000Z/Ideas")).expect("folders");
    junction(&f.trash().join(r"20261217T110000Z\Ideas\Out"), &f.outside);

    let whole = f.root.trashed_item("20261217T100000Z").expect("item");
    assert!(whole.link && !whole.restorable());
    let inner = f.root.trashed_item("20261217T110000Z").expect("item");
    assert!(inner.link && !inner.restorable());
    assert_eq!(inner.place, Some(rel("Ideas/Out")));
    assert!(matches!(
        f.root.restore("20261217T110000Z", &rel("Ideas/Out")),
        Err(FsError::IsLink)
    ));
    f.outside_kept();
}

#[test]
fn deleting_for_good_removes_links_but_not_what_they_point_to() {
    let f = fixture();
    let before = TreeSnapshot::of(&f.outside);
    fs::create_dir_all(f.trash()).expect("trash");
    junction(&f.trash().join("20261217T100000Z"), &f.outside);
    f.in_trash("20261217T110000Z/Ideas/a.md", "a");
    f.in_trash("20261217T110000Z/Ideas/b.md", "b");
    junction(&f.trash().join(r"20261217T110000Z\Ideas\Out"), &f.outside);

    f.root
        .delete_trashed("20261217T100000Z")
        .expect("link deleted");
    f.root
        .delete_trashed("20261217T110000Z")
        .expect("folder deleted");
    assert!(f.list().is_empty());
    assert_eq!(TreeSnapshot::of(&f.outside), before);
    f.outside_kept();
}

#[test]
fn emptying_removes_everything_inside_the_trash_only() {
    let f = fixture();
    f.file("Ideas/keep.md", "keep");
    f.file("Ideas/plan.md", "plan");
    f.root.trash(&rel("Ideas/plan.md")).expect("trashed");
    f.in_trash("loose.md", "loose");
    junction(&f.trash().join("link"), &f.outside);
    let outside = TreeSnapshot::of(&f.outside);

    let emptied = f.root.empty_trash().expect("emptied");
    assert_eq!(
        emptied,
        Emptied {
            removed: 3,
            left: 0
        }
    );
    assert!(f.list().is_empty());
    assert!(f.trash().is_dir());
    assert_eq!(f.text("Ideas/keep.md"), "keep");
    assert_eq!(TreeSnapshot::of(&f.outside), outside);
}

#[test]
fn a_trash_that_is_a_link_is_refused() {
    let f = fixture();
    junction(&f.trash(), &f.outside);
    assert!(matches!(f.root.trashed(1000), Err(FsError::WrongKind)));
    assert!(matches!(f.root.empty_trash(), Err(FsError::WrongKind)));
    assert!(matches!(
        f.root.delete_trashed("keep.md"),
        Err(FsError::WrongKind)
    ));
    f.outside_kept();
}

#[test]
fn an_item_holding_a_read_only_file_stays_whole_and_is_counted() {
    let f = fixture();
    f.in_trash("20261217T100000Z/Ideas/a.md", "a");
    f.in_trash("20261217T100000Z/Ideas/b.md", "b");
    f.in_trash("20261217T110000Z/c.md", "c");
    f.in_trash("20261217T120000Z/d.md", "d");
    read_only(&f.trash().join("20261217T100000Z/Ideas/a.md"));
    read_only(&f.trash().join("20261217T110000Z/c.md"));
    let before = TreeSnapshot::of(&f.trash().join("20261217T100000Z"));

    assert!(matches!(
        f.root.delete_trashed("20261217T100000Z"),
        Err(FsError::ReadOnly)
    ));
    assert_eq!(
        TreeSnapshot::of(&f.trash().join("20261217T100000Z")),
        before
    );
    assert_eq!(
        f.root.empty_trash().expect("emptied"),
        Emptied {
            removed: 1,
            left: 2
        }
    );
    assert_eq!(f.list().len(), 2);
}
