//! The notes' trash through the commands (M5-018): a note and a folder trashed in
//! Liurium come back where they were and show in the tree again; a taken place gets a
//! proposal and is never replaced; deleting for good only reaches the trash.

use std::fs;

use super::CommandError;
use super::note_trash::RestoreOutcome;
use super::tests::{opened_garden, tree_paths};
use crate::test_support::temp_dir;

#[test]
fn a_trashed_note_and_folder_are_listed_and_come_back_into_the_tree() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    fs::create_dir_all(root.join("Ideas/Sub")).expect("folders");
    fs::write(root.join("Ideas/Sub/a.md"), "a").expect("note");
    fs::write(root.join("Ideas/b.md"), "b").expect("note");
    fs::write(root.join("Plan.md"), "plan").expect("note");
    workspace.trash_entry("Plan.md").expect("trashed");
    workspace.trash_entry("Ideas").expect("trashed");
    assert!(tree_paths(&workspace).0.is_empty());

    let trash = workspace.notes_trash().expect("trash");
    assert_eq!(trash.total, 2);
    assert!(!trash.read_only);
    let mut shown: Vec<_> = trash
        .items
        .iter()
        .map(|item| {
            (
                item.name.as_str(),
                item.folder_path.as_deref(),
                item.folder,
                item.restorable,
            )
        })
        .collect();
    shown.sort_unstable();
    assert_eq!(
        shown,
        [
            ("Ideas", Some(""), true, true),
            ("Plan.md", Some(""), false, true)
        ]
    );

    for item in &trash.items {
        let outcome = workspace
            .restore_trashed_note(&item.id, None)
            .expect("restored");
        assert!(matches!(outcome, RestoreOutcome::Restored { .. }));
    }
    let (mut notes, _) = tree_paths(&workspace);
    notes.sort();
    assert_eq!(notes, ["Ideas/Sub/a.md", "Ideas/b.md", "Plan.md"]);
    assert_eq!(
        fs::read_to_string(root.join("Plan.md")).expect("note"),
        "plan"
    );
    assert_eq!(workspace.notes_trash().expect("trash").total, 0);
}

#[test]
fn a_taken_place_gets_a_proposal_and_a_chosen_name_is_checked() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    fs::write(root.join("Plan.md"), "old").expect("note");
    workspace.trash_entry("Plan.md").expect("trashed");
    fs::write(root.join("Plan.md"), "new").expect("note");
    let id = workspace.notes_trash().expect("trash").items[0].id.clone();

    assert_eq!(
        workspace.restore_trashed_note(&id, None).expect("asked"),
        RestoreOutcome::Taken {
            name: "Plan.md".to_owned(),
            proposal: "Plan 2.md".to_owned()
        }
    );
    assert_eq!(
        fs::read_to_string(root.join("Plan.md")).expect("note"),
        "new"
    );

    for (name, error) in [
        (".hidden", CommandError::SkippedName),
        ("a/b", CommandError::InvalidPath),
        ("", CommandError::SkippedName),
    ] {
        assert_eq!(
            workspace.restore_trashed_note(&id, Some(name)).unwrap_err(),
            error,
            "{name}"
        );
    }
    // A typed name without an ending becomes a note, as when creating one.
    assert_eq!(
        workspace
            .restore_trashed_note(&id, Some("Plan old"))
            .expect("restored"),
        RestoreOutcome::Restored {
            path: "Plan old.md".to_owned()
        }
    );
    assert_eq!(
        fs::read_to_string(root.join("Plan old.md")).expect("note"),
        "old"
    );
}

#[test]
fn deleting_for_good_reaches_only_the_named_item_and_emptying_the_rest() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    for name in ["a.md", "b.md", "c.md", "keep.md"] {
        fs::write(root.join(name), name).expect("note");
    }
    for name in ["a.md", "b.md", "c.md"] {
        workspace.trash_entry(name).expect("trashed");
    }
    let trash = workspace.notes_trash().expect("trash");
    let a = trash
        .items
        .iter()
        .find(|item| item.name == "a.md")
        .expect("a");

    workspace.delete_trashed_note(&a.id).expect("deleted");
    let left: Vec<_> = workspace
        .notes_trash()
        .expect("trash")
        .items
        .into_iter()
        .map(|item| item.name)
        .collect();
    assert_eq!(left.len(), 2);
    assert!(!left.contains(&"a.md".to_owned()));

    let emptied = workspace.empty_notes_trash().expect("emptied");
    assert_eq!((emptied.removed, emptied.left), (2, 0));
    assert_eq!(workspace.notes_trash().expect("trash").total, 0);
    assert_eq!(tree_paths(&workspace).0, ["keep.md"]);
}

#[test]
fn ids_that_are_no_plain_name_are_refused() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    fs::write(root.join("Plan.md"), "plan").expect("note");
    workspace.trash_entry("Plan.md").expect("trashed");
    for id in ["..", "../Plan.md", "a/b", ""] {
        assert!(workspace.delete_trashed_note(id).is_err(), "{id}");
        assert!(workspace.restore_trashed_note(id, None).is_err(), "{id}");
    }
    assert_eq!(
        workspace
            .delete_trashed_note("20000101T000000Z")
            .unwrap_err(),
        CommandError::NotFound
    );
    assert_eq!(workspace.notes_trash().expect("trash").total, 1);
}
