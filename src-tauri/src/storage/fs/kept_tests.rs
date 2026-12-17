use std::{fs, path::PathBuf};

use super::{AGENT_DIR, FsError, KeptText, ProjectRoot};
use crate::test_support::{junction, temp_dir};

struct Place {
    root: ProjectRoot,
    agent: PathBuf,
    dir: tempfile::TempDir,
}

fn place() -> Place {
    let dir = temp_dir();
    let folder = dir.path().join("Garden");
    fs::create_dir_all(folder.join(".liurium")).expect("folder");
    Place {
        root: ProjectRoot::open(&folder).expect("root"),
        agent: folder.join(".liurium").join(AGENT_DIR),
        dir,
    }
}

/// Puts a kept text in place as an earlier connection left it.
fn earlier(place: &Place, folder: &str, bytes: usize) {
    fs::create_dir_all(place.agent.join(folder)).expect("folder");
    fs::write(place.agent.join(folder).join("1.md"), vec![b'x'; bytes]).expect("file");
}

#[test]
fn texts_of_one_connection_are_kept_side_by_side_and_come_back() {
    let place = place();
    let first = place.root.keep_text(None, &[], b"one").expect("kept");
    let own = first.folder.clone();
    let second = place
        .root
        .keep_text(Some(&own), std::slice::from_ref(&own), b"two")
        .expect("kept");
    assert_eq!(second.folder, own);
    assert_eq!(first.stored(), format!("{own}/1"));
    assert_eq!(second.stored(), format!("{own}/2"));
    for (kept, text) in [(&first, b"one"), (&second, b"two")] {
        assert!(place.root.has_kept(kept));
        assert_eq!(place.root.kept_text(kept, 10).expect("text"), text);
        assert_eq!(KeptText::parse(&kept.stored()).as_ref(), Some(kept));
    }
    // Another connection gets a folder of its own, also within the same second.
    let other = place.root.keep_text(None, &[own], b"three").expect("kept");
    assert_ne!(other.folder, first.folder);

    let ignored = fs::read_to_string(place.agent.parent().expect("liurium").join(".gitignore"))
        .expect("file");
    assert_eq!(ignored.matches("agent/").count(), 1);

    place.root.forget_kept(&second);
    assert!(!place.root.has_kept(&second));
    assert!(matches!(
        place.root.kept_text(&second, 10),
        Err(FsError::NotFound)
    ));
}

#[test]
fn the_oldest_go_when_there_is_no_room_but_never_those_of_agents_here() {
    let place = place();
    for (folder, bytes) in [
        ("20260101T000000Z", 40),
        ("20260102T000000Z-10", 20),
        ("20260102T000000Z-2", 20),
        ("20260103T000000Z", 10),
    ] {
        earlier(&place, folder, bytes);
    }
    let here = ["20260101T000000Z".to_owned()];
    let there = |folder: &str| place.agent.join(folder).exists();

    let kept = place.root.keep_within(None, &here, &[b'y'; 30], 100);
    let kept = kept.expect("kept");
    assert!(there("20260101T000000Z"), "its agent is still here");
    assert!(!there("20260102T000000Z-2"), "the oldest of the others");
    assert!(there("20260102T000000Z-10"), "enough room by now");
    assert!(there("20260103T000000Z"));

    // Its own texts stay as well: what does not fit then is refused.
    let own = Some(kept.folder.as_str());
    let full = place.root.keep_within(own, &here, &[b'y'; 31], 100);
    assert!(matches!(full, Err(FsError::TooLarge { max: 100, .. })));
    assert!(place.root.has_kept(&kept));
    assert!(there("20260101T000000Z"));
}

#[test]
fn only_files_liurium_made_are_deleted_for_room() {
    let place = place();
    earlier(&place, "20260101T000000Z", 60);
    let foreign = place.agent.join("20260101T000000Z").join("mine.txt");
    fs::write(&foreign, "mine").expect("file");
    earlier(&place, "holiday", 60);
    place
        .root
        .keep_within(None, &[], &[b'y'; 60], 100)
        .expect("kept");
    assert!(!place.agent.join("20260101T000000Z").join("1.md").exists());
    assert!(foreign.exists());
    assert!(place.agent.join("holiday").join("1.md").exists());
}

#[test]
fn links_at_liuriums_own_places_are_refused() {
    let place = place();
    let elsewhere = place.dir.path().join("Elsewhere");
    fs::create_dir_all(elsewhere.join("20260101T000000Z")).expect("folder");
    fs::write(elsewhere.join("20260101T000000Z").join("1.md"), "secret").expect("file");
    let kept = KeptText::parse("20260101T000000Z/1").expect("name");

    // The whole folder leads elsewhere.
    junction(&place.agent, &elsewhere);
    assert!(place.root.keep_text(None, &[], b"one").is_err());
    assert!(!place.root.has_kept(&kept));
    assert!(place.root.kept_text(&kept, 10).is_err());
    fs::remove_dir(&place.agent).expect("link removed");

    // Only one connection's folder does.
    fs::create_dir(&place.agent).expect("folder");
    let linked = place.agent.join("20260101T000000Z");
    junction(&linked, &elsewhere.join("20260101T000000Z"));
    assert!(!place.root.has_kept(&kept));
    assert!(place.root.kept_text(&kept, 10).is_err());
    let own = Some("20260101T000000Z");
    assert!(place.root.keep_text(own, &[], b"one").is_err());
    // And it is not emptied for room.
    place
        .root
        .keep_within(None, &[], &[b'y'; 8], 10)
        .expect("kept");
    assert!(elsewhere.join("20260101T000000Z").join("1.md").exists());
}

#[test]
fn a_stored_place_is_a_time_and_a_number_and_nothing_else() {
    for right in ["20260101T000000Z/1", "20260101T000000Z-12/345"] {
        let kept = KeptText::parse(right).expect("a place");
        assert_eq!(kept.stored(), right);
    }
    for wrong in [
        "",
        "20260101T000000Z",
        "20260101T000000Z/",
        "20260101T000000Z/x",
        "20260101T000000Z/01",
        "20260101T000000Z/-1",
        "20260101T000000Z/1/2",
        "20260101T000000Z/..",
        "20260101T000000Z-/1",
        "20260101T000000Z-a/1",
        "20260101t000000z/1",
        "2026010１T000000Z/1",
        "../20260101T000000Z/1",
        "../../project.db/1",
        "C:/20260101T000000Z/1",
        "20260101T000000Z/99999999999",
    ] {
        assert_eq!(KeptText::parse(wrong), None, "{wrong:?}");
    }
}
