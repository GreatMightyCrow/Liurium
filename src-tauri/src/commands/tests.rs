use std::{io, path::PathBuf, time::Duration};

use rusqlite::Connection;
use serde_json::{Value, json};

use super::closing::{CloseChoice, CloseOutcome, CloseQuestion, CloseReason};
use super::projects::{AddOutcome, CurrentProject, ProjectInfo, ProjectStatus, Workspace, checked};
use super::settings::SettingsView;
use super::*;
use crate::domain::projects::{ProjectCopy, ProjectError};
use crate::domain::settings::{SettingKey, Settings, StartWith, Zoom};
use crate::domain::sync::{SyncRoot, SyncTool};
use crate::frame::FrameStyle;
use crate::storage::db::Kind;
use crate::storage::fs::{FsError, PathRule};
use crate::test_support::{
    Snapshot, TreeSnapshot, app_data, current, damage, liurium_database, project, temp_dir,
};
use crate::theme::{Mode, ThemeChoice};

fn to_json(value: &impl Serialize) -> Value {
    serde_json::to_value(value).expect("serializable")
}

#[test]
fn errors_cross_ipc_as_a_kind_with_camel_case_fields() {
    assert_eq!(
        to_json(&CommandError::Changed),
        json!({ "kind": "changed" })
    );
    assert_eq!(
        to_json(&CommandError::NewerVersion),
        json!({ "kind": "newerVersion" })
    );
    assert_eq!(
        to_json(&CommandError::TooLarge { max_bytes: 10 }),
        json!({ "kind": "tooLarge", "maxBytes": 10 })
    );
}

#[test]
fn database_errors_map_to_what_the_user_can_act_on() {
    let cases = [
        (DbError::Missing, CommandError::NotFound),
        (DbError::NotLiurium, CommandError::Damaged),
        (DbError::Corrupt, CommandError::Damaged),
        (
            DbError::NewerSchema {
                found: 3,
                supported: 1,
            },
            CommandError::NewerVersion,
        ),
        (DbError::Locked, CommandError::Locked),
        (DbError::DiskFull, CommandError::DiskFull),
        (DbError::ReadOnly, CommandError::ReadOnly),
        (
            DbError::Migration {
                version: 2,
                source: rusqlite::Error::InvalidQuery,
            },
            CommandError::UpgradeFailed,
        ),
        (
            DbError::JournalMode {
                wanted: "wal",
                got: "delete".into(),
            },
            CommandError::Internal,
        ),
        (
            DbError::Sqlite(rusqlite::Error::InvalidQuery),
            CommandError::Internal,
        ),
    ];
    for (error, expected) in cases {
        let shown = format!("{error:?}");
        assert_eq!(CommandError::from(error), expected, "{shown}");
    }
}

#[test]
fn file_errors_map_to_what_the_user_can_act_on() {
    let cases = [
        (
            FsError::InvalidPath(PathRule::Reserved),
            CommandError::InvalidPath,
        ),
        (FsError::OutsideRoot, CommandError::OutsideProject),
        (FsError::Protected, CommandError::Protected),
        (FsError::BrokenLink, CommandError::BrokenLink),
        (FsError::NotFound, CommandError::NotFound),
        (FsError::WrongKind, CommandError::WrongKind),
        (FsError::AlreadyExists, CommandError::AlreadyExists),
        (FsError::Changed, CommandError::Changed),
        (FsError::ReadOnly, CommandError::ReadOnly),
        (
            FsError::TooLarge { len: 20, max: 10 },
            CommandError::TooLarge { max_bytes: 10 },
        ),
    ];
    for (error, expected) in cases {
        let shown = format!("{error:?}");
        assert_eq!(CommandError::from(error), expected, "{shown}");
    }
}

#[test]
fn operating_system_details_never_cross_ipc() {
    let secret = r"C:\Users\Someone\notes\diary.md: access denied";
    let file = CommandError::from(FsError::Io(io::Error::other(secret)));
    let database = CommandError::from(DbError::Io(io::Error::other(secret)));

    for error in [file, database] {
        assert_eq!(to_json(&error), json!({ "kind": "internal" }));
    }
}

#[test]
fn a_new_app_folder_is_ready() {
    let dir = temp_dir();
    let startup = Startup::open(Some(&dir.path().join("app")));

    assert_eq!(startup.data, DataStatus::Ready);
    assert!(dir.path().join(r"app\app.db").is_file());
}

#[test]
fn a_damaged_app_database_is_reported_as_recovered() {
    let dir = temp_dir();
    let path = dir.path().join("app.db");
    drop(liurium_database(&path, Kind::App, current(Kind::App)));
    damage(&path);

    let startup = Startup::open(Some(dir.path()));

    assert_eq!(startup.data, DataStatus::Recovered);
}

#[test]
fn a_newer_app_database_is_reported_as_failed() {
    let dir = temp_dir();
    let path = app_data(dir.path(), &[]);
    Connection::open(&path)
        .expect("database")
        .pragma_update(None, "user_version", 9)
        .expect("version");
    let before = Snapshot::of(&path);

    let startup = Startup::open(Some(dir.path()));
    before.assert_unchanged(&path);

    assert_eq!(
        to_json(&startup.data),
        json!({ "state": "failed", "error": { "kind": "newerVersion" } })
    );
}

#[test]
fn a_missing_app_folder_path_is_an_internal_failure() {
    assert_eq!(
        Startup::open(None).data,
        DataStatus::Failed {
            error: CommandError::Internal
        }
    );
}

#[test]
fn app_info_uses_camel_case_names() {
    let info = AppInfo {
        version: "0.1.0".into(),
        data: DataStatus::Recovered,
    };
    assert_eq!(
        to_json(&info),
        json!({ "version": "0.1.0", "data": { "state": "recovered" } })
    );
}

#[test]
fn project_errors_map_to_what_the_user_can_act_on() {
    let cases = [
        (ProjectError::Fs(FsError::ReadOnly), CommandError::ReadOnly),
        (ProjectError::Db(DbError::Locked), CommandError::Locked),
        (ProjectError::Unsuitable, CommandError::UnsuitableFolder),
        (ProjectError::Damaged, CommandError::Damaged),
        (ProjectError::Unknown, CommandError::NotFound),
        (ProjectError::OtherProject, CommandError::OtherProject),
        (
            ProjectError::Duplicate(Box::new(ProjectCopy {
                folder: PathBuf::from(r"C:\Notes - Copy"),
                display: r"C:\Notes - Copy".to_owned(),
                id: "00000000-0000-4000-8000-000000000001".to_owned(),
                original_name: "Notes".to_owned(),
                original_folder: r"C:\Notes".to_owned(),
            })),
            CommandError::DuplicateProject,
        ),
        (ProjectError::Changed, CommandError::Changed),
        (ProjectError::NoProject, CommandError::NoProject),
        (ProjectError::InvalidName, CommandError::InvalidName),
    ];
    for (error, expected) in cases {
        let shown = format!("{error:?}");
        assert_eq!(CommandError::from(error), expected, "{shown}");
    }
}

/// Like the app's start: the stored settings decide whether the last project reopens.
pub(super) fn workspace(app_dir: &Path) -> Workspace {
    let startup = Startup::open(Some(app_dir));
    Workspace::new(
        Some(app_dir.to_owned()),
        &startup.data,
        Vec::new(),
        startup.settings.settings.startup,
    )
}

/// Adds a folder that is no copy.
#[track_caller]
pub(super) fn added(workspace: &Workspace, folder: &Path) -> ProjectInfo {
    match workspace.add(folder).expect("added") {
        AddOutcome::Added { project } => project,
        outcome => panic!("{outcome:?}"),
    }
}

#[test]
fn a_first_start_has_no_current_project() {
    let dir = temp_dir();

    let current = workspace(&dir.path().join("app"))
        .current()
        .expect("current");

    assert_eq!(to_json(&current), json!({ "state": "none" }));
}

#[test]
fn the_added_project_opens_again_after_a_restart() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let fixture = project(dir.path(), "Garden", current(Kind::Project));
    let added = added(&workspace(&app_dir), &fixture.root);

    let restarted = workspace(&app_dir).current().expect("current");

    assert_eq!(added.id, fixture.id);
    assert_eq!(
        restarted,
        CurrentProject::Open {
            project: added.clone()
        }
    );
    // The long path without `\\?\`: CI's temp folder is a short 8.3 name.
    let long = std::fs::canonicalize(&fixture.root).expect("folder");
    assert_eq!(
        to_json(&added)["folder"],
        json!(long.to_string_lossy().trim_start_matches(r"\\?\"))
    );
    assert_eq!(to_json(&added)["readOnly"], json!(false));
}

#[test]
fn a_project_that_cannot_be_reopened_is_named_with_the_reason() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let fixture = project(dir.path(), "Garden", current(Kind::Project));
    added(&workspace(&app_dir), &fixture.root);
    std::fs::remove_dir_all(&fixture.root).expect("folder gone");

    let restarted = workspace(&app_dir).current().expect("current");

    assert_eq!(
        to_json(&restarted),
        json!({
            "state": "unavailable",
            "id": fixture.id,
            "name": "Garden",
            "error": { "kind": "notFound" }
        })
    );
}

fn statuses(workspace: &Workspace) -> Vec<(String, ProjectStatus)> {
    workspace
        .list()
        .expect("list")
        .into_iter()
        .map(|entry| (entry.name, entry.status))
        .collect()
}

#[test]
fn the_list_marks_the_open_and_the_missing_projects() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    // Names in the same order as the opening times, which can share a millisecond.
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    let notes = project(dir.path(), "Notes", current(Kind::Project));
    let old = project(dir.path(), "Old", current(Kind::Project));
    let workspace = workspace(&app_dir);
    for fixture in [&old, &notes, &garden] {
        added(&workspace, &fixture.root);
    }
    std::fs::rename(&old.root, dir.path().join("Moved")).expect("move");

    // A fresh workspace, as after a restart, that lists before anything else.
    let restarted = statuses(&self::workspace(&app_dir));

    assert_eq!(
        restarted,
        [
            ("Garden".to_owned(), ProjectStatus::Open),
            ("Notes".to_owned(), ProjectStatus::Available),
            ("Old".to_owned(), ProjectStatus::Missing),
        ]
    );
    let entry = &workspace.list().expect("list")[0];
    assert_eq!(
        to_json(entry)
            .as_object()
            .map(|object| object.keys().cloned().collect::<Vec<_>>()),
        Some(vec![
            "folder".to_owned(),
            "id".to_owned(),
            "lastOpenedAt".to_owned(),
            "name".to_owned(),
            "status".to_owned()
        ])
    );
    assert_eq!(to_json(&entry.status), json!("open"));
}

#[test]
fn opening_another_project_makes_it_the_open_one() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    let work = project(dir.path(), "Work", current(Kind::Project));
    let workspace = workspace(&app_dir);
    added(&workspace, &garden.root);
    added(&workspace, &work.root);

    let opened = workspace.open(&garden.id).expect("opened");

    assert_eq!(opened.name, "Garden");
    assert_eq!(
        workspace.current().expect("current"),
        CurrentProject::Open { project: opened }
    );
    assert_eq!(
        statuses(&workspace)[0],
        ("Garden".to_owned(), ProjectStatus::Open)
    );
}

#[test]
fn a_project_that_fails_to_open_leaves_the_open_one_open() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    let work = project(dir.path(), "Work", current(Kind::Project));
    let workspace = workspace(&app_dir);
    added(&workspace, &garden.root);
    let open = added(&workspace, &work.root);
    std::fs::remove_dir_all(&garden.root).expect("gone");

    assert_eq!(workspace.open(&garden.id), Err(CommandError::NotFound));
    assert_eq!(
        workspace.current().expect("current"),
        CurrentProject::Open { project: open }
    );
}

#[test]
fn renaming_the_open_project_updates_what_the_page_is_shown() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    let work = project(dir.path(), "Work", current(Kind::Project));
    let workspace = workspace(&app_dir);
    added(&workspace, &work.root);
    added(&workspace, &garden.root);

    workspace
        .rename(&garden.id, "Kitchen")
        .expect("renamed open");
    workspace
        .rename(&work.id, "Office")
        .expect("renamed closed");

    let CurrentProject::Open { project } = workspace.current().expect("current") else {
        panic!("a project is open");
    };
    assert_eq!(project.name, "Kitchen");
    assert_eq!(
        statuses(&workspace),
        [
            ("Kitchen".to_owned(), ProjectStatus::Open),
            ("Office".to_owned(), ProjectStatus::Available)
        ]
    );
    assert_eq!(
        workspace.rename(&work.id, " "),
        Err(CommandError::InvalidName)
    );
}

#[test]
fn removing_the_open_project_closes_it_and_keeps_its_folder() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    let work = project(dir.path(), "Work", current(Kind::Project));
    let workspace = workspace(&app_dir);
    added(&workspace, &work.root);
    added(&workspace, &garden.root);

    workspace.remove(&work.id).expect("removed closed");
    assert!(matches!(
        workspace.current().expect("current"),
        CurrentProject::Open { .. }
    ));
    let before = TreeSnapshot::of(&garden.root);
    workspace.remove(&garden.id).expect("removed open");

    assert_eq!(workspace.current().expect("current"), CurrentProject::None);
    assert!(workspace.list().expect("list").is_empty());
    before.assert_unchanged(&garden.root);
    assert_eq!(workspace.remove(&garden.id), Err(CommandError::NotFound));
}

#[test]
fn a_located_project_becomes_the_open_one() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    added(&workspace(&app_dir), &garden.root);
    let moved = dir.path().join("Moved");
    std::fs::rename(&garden.root, &moved).expect("move");
    let workspace = workspace(&app_dir);
    assert!(matches!(
        workspace.current().expect("current"),
        CurrentProject::Unavailable { .. }
    ));

    let located = workspace.locate(&garden.id, &moved).expect("located");

    assert_eq!(located.id, garden.id);
    assert_eq!(
        workspace.current().expect("current"),
        CurrentProject::Open { project: located }
    );
    assert_eq!(
        statuses(&workspace),
        [("Garden".to_owned(), ProjectStatus::Open)]
    );
}

#[test]
fn ids_from_the_page_must_be_project_ids() {
    assert_eq!(
        checked("00000000-0000-4000-8000-000000000001"),
        Ok("00000000-0000-4000-8000-000000000001")
    );
    for bad in [
        "",
        "..",
        r"C:\Users",
        "00000000-0000-4000-8000-00000000000Z",
    ] {
        assert_eq!(checked(bad), Err(CommandError::NotFound), "{bad}");
    }
}

fn stored_settings(app_dir: &Path) -> Settings {
    let conn =
        db::open(&app_dir.join("app.db"), Kind::App, db::OpenMode::Existing).expect("app.db");
    stored::load(&conn).expect("settings").settings
}

const CHOSEN: Settings = Settings {
    theme: ThemeChoice::Mint,
    mode: Mode::Dark,
    frame: FrameStyle::Native,
    startup: StartWith::ProjectList,
    // Other steps: domain/settings/tests.rs; the field stays private to keep them valid.
    zoom: Zoom::DEFAULT,
};

#[test]
fn the_start_reads_the_stored_settings() {
    let dir = temp_dir();
    app_data(dir.path(), &[]);
    stored::save(
        &mut db::open(
            &dir.path().join("app.db"),
            Kind::App,
            db::OpenMode::Existing,
        )
        .expect("app.db"),
        &CHOSEN,
    )
    .expect("save");

    let startup = Startup::open(Some(dir.path()));

    assert_eq!(startup.settings.settings, CHOSEN);
    assert!(startup.settings.fell_back.is_empty());
}

#[test]
fn without_app_data_the_start_uses_the_default_settings() {
    let dir = temp_dir();
    let path = app_data(dir.path(), &[]);
    Connection::open(&path)
        .expect("database")
        .pragma_update(None, "user_version", 9)
        .expect("version");

    assert_eq!(Startup::open(Some(dir.path())).settings, Loaded::default());
    assert_eq!(Startup::open(None).settings, Loaded::default());
}

#[test]
fn updating_saves_applies_and_forgets_old_fallbacks() {
    let dir = temp_dir();
    let workspace = workspace(dir.path());
    let preferences = Preferences::new(Loaded {
        settings: Settings::default(),
        fell_back: vec![SettingKey::Theme],
    });
    let mut applied = None;

    let view = preferences
        .update(CHOSEN, &workspace, |settings| applied = Some(*settings))
        .expect("update");

    assert_eq!(applied, Some(CHOSEN));
    assert_eq!(
        view,
        SettingsView {
            settings: CHOSEN,
            frame_at_start: FrameStyle::Liurium,
            fell_back: Vec::new(),
            zoom_steps: Zoom::STEPS.to_vec(),
        }
    );
    assert_eq!(preferences.settings(), CHOSEN);
    assert_eq!(stored_settings(dir.path()), CHOSEN);
}

#[test]
fn a_failed_save_applies_nothing() {
    let failed = DataStatus::Failed {
        error: CommandError::NewerVersion,
    };
    let workspace = Workspace::new(
        Some(PathBuf::from("unused")),
        &failed,
        Vec::new(),
        StartWith::default(),
    );
    let preferences = Preferences::new(Loaded::default());
    let mut applied = false;

    let result = preferences.update(CHOSEN, &workspace, |_| applied = true);

    assert_eq!(result, Err(CommandError::NewerVersion));
    assert!(!applied);
    assert_eq!(preferences.settings(), Settings::default());
}

#[test]
fn settings_from_the_page_must_be_allowed_values() {
    let valid = json!({
        "theme": "mint-graphite", "mode": "light", "frame": "hidden",
        "startup": "projectList", "zoom": 125
    });
    assert!(serde_json::from_value::<Settings>(valid.clone()).is_ok());
    let with = |key: &str, value: Value| {
        let mut changed = valid.clone();
        changed[key] = value;
        changed
    };
    let mut missing = valid.clone();
    missing.as_object_mut().expect("object").remove("zoom");
    for invalid in [
        with("theme", json!("violet")),
        with("mode", json!("auto")),
        with("frame", json!("frameless")),
        with("startup", json!("dashboard")),
        with("zoom", json!(130)),
        with("zoom", json!(-100)),
        with("zoom", json!("125")),
        with("path", json!("C:\\")),
        missing,
    ] {
        assert!(
            serde_json::from_value::<Settings>(invalid.clone()).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn the_settings_view_uses_camel_case_names() {
    let view = Preferences::new(Loaded {
        settings: CHOSEN,
        fell_back: vec![SettingKey::Mode],
    })
    .view()
    .expect("view");

    assert_eq!(
        to_json(&view),
        json!({
            "settings": {
                "theme": "mint", "mode": "dark", "frame": "native",
                "startup": "projectList", "zoom": 100
            },
            "frameAtStart": "native",
            "fellBack": ["mode"],
            "zoomSteps": [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200],
        })
    );
}

#[test]
fn without_app_data_project_commands_report_why() {
    let failed = DataStatus::Failed {
        error: CommandError::NewerVersion,
    };
    let workspace = Workspace::new(
        Some(PathBuf::from("unused")),
        &failed,
        Vec::new(),
        StartWith::default(),
    );

    assert_eq!(workspace.current(), Err(CommandError::NewerVersion));
    assert_eq!(
        workspace.add(Path::new("unused")),
        Err(CommandError::NewerVersion)
    );
    let id = "00000000-0000-4000-8000-000000000001";
    assert_eq!(workspace.list(), Err(CommandError::NewerVersion));
    assert_eq!(workspace.open(id), Err(CommandError::NewerVersion));
    assert_eq!(workspace.rename(id, "x"), Err(CommandError::NewerVersion));
    assert_eq!(workspace.remove(id), Err(CommandError::NewerVersion));
    assert_eq!(
        workspace.locate(id, Path::new("unused")),
        Err(CommandError::NewerVersion)
    );
    assert_eq!(workspace.data_info(), Err(CommandError::NewerVersion));
    assert_eq!(workspace.prune_backups(), Err(CommandError::NewerVersion));
    assert_eq!(
        workspace.reset_sync_warnings(),
        Err(CommandError::NewerVersion)
    );
}

fn synced_workspace(app_dir: &Path, onedrive: &Path) -> Workspace {
    let startup = Startup::open(Some(app_dir));
    let roots = vec![SyncRoot {
        tool: SyncTool::OneDrive,
        folder: onedrive.to_owned(),
    }];
    Workspace::new(
        Some(app_dir.to_owned()),
        &startup.data,
        roots,
        startup.settings.settings.startup,
    )
}

fn synced_by(current: &CurrentProject) -> Option<SyncTool> {
    match current {
        CurrentProject::Open { project } => project.synced_by,
        _ => panic!("a project is open"),
    }
}

#[test]
fn a_project_in_a_sync_folder_is_warned_about_once() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let onedrive = dir.path().join("OneDrive");
    let fixture = project(&onedrive, "Garden", current(Kind::Project));
    let workspace = synced_workspace(&app_dir, &onedrive);

    let added = added(&workspace, &fixture.root);
    assert_eq!(added.synced_by, Some(SyncTool::OneDrive));
    assert_eq!(to_json(&added)["syncedBy"], json!("oneDrive"));
    // The page asks again while the project stays open: still shown in this session.
    let shown = workspace.current().expect("current");
    assert_eq!(synced_by(&shown), Some(SyncTool::OneDrive));

    let reopened = workspace.open(&fixture.id).expect("opened");
    assert_eq!(reopened.synced_by, None);
    let restarted = synced_workspace(&app_dir, &onedrive);
    assert_eq!(synced_by(&restarted.current().expect("current")), None);
}

#[test]
fn a_project_reopened_at_start_gets_its_first_warning_then() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let onedrive = dir.path().join("OneDrive");
    let fixture = project(&onedrive, "Garden", current(Kind::Project));
    // Added before Liurium knew the folder was synced.
    added(&workspace(&app_dir), &fixture.root);

    let restarted = synced_workspace(&app_dir, &onedrive);
    assert_eq!(
        synced_by(&restarted.current().expect("current")),
        Some(SyncTool::OneDrive)
    );
    restarted.rename(&fixture.id, "Kitchen").expect("renamed");
    let renamed = restarted.current().expect("current");
    assert_eq!(synced_by(&renamed), Some(SyncTool::OneDrive));

    let again = synced_workspace(&app_dir, &onedrive);
    assert_eq!(synced_by(&again.current().expect("current")), None);
}

#[test]
fn a_project_outside_sync_folders_is_not_warned_about() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let onedrive = dir.path().join("OneDrive");
    std::fs::create_dir(&onedrive).expect("sync folder");
    let fixture = project(dir.path(), "Garden", current(Kind::Project));
    let workspace = synced_workspace(&app_dir, &onedrive);

    let added = added(&workspace, &fixture.root);

    assert_eq!(added.synced_by, None);
    assert_eq!(to_json(&added)["syncedBy"], json!(null));
}

/// A registered and open project "Original" and a folder "Copy" with a copy of its
/// `project.db`.
fn original_and_copy(dir: &Path, workspace: &Workspace) -> (ProjectInfo, PathBuf) {
    let fixture = project(dir, "Original", current(Kind::Project));
    let original = added(workspace, &fixture.root);
    let copy = dir.join("Copy");
    std::fs::create_dir_all(copy.join(".liurium")).expect("folders");
    std::fs::copy(fixture.database(), copy.join(".liurium").join("project.db")).expect("copy");
    (original, copy)
}

#[test]
fn adding_a_copy_asks_and_keeps_the_open_project_open() {
    let dir = temp_dir();
    let workspace = workspace(&dir.path().join("app"));
    let (original, copy) = original_and_copy(dir.path(), &workspace);
    let before = TreeSnapshot::of(&copy);

    let outcome = workspace.add(&copy).expect("asked");

    let long = std::fs::canonicalize(&copy).expect("folder");
    assert_eq!(
        to_json(&outcome),
        json!({
            "state": "copy",
            "folder": long.to_string_lossy().trim_start_matches(r"\\?\"),
            "originalName": "Original",
            "originalFolder": original.folder,
        })
    );
    before.assert_unchanged(&copy);
    assert_eq!(
        workspace.current().expect("current"),
        CurrentProject::Open { project: original }
    );
    assert_eq!(workspace.list().expect("list").len(), 1);
}

#[test]
fn separating_the_copy_opens_it_as_its_own_project() {
    let dir = temp_dir();
    let workspace = workspace(&dir.path().join("app"));
    let (original, copy) = original_and_copy(dir.path(), &workspace);
    workspace.add(&copy).expect("asked");

    let separated = workspace.separate_copy().expect("separated");

    assert_ne!(separated.id, original.id);
    assert_eq!(separated.name, "Copy");
    assert_eq!(
        workspace.current().expect("current"),
        CurrentProject::Open {
            project: separated.clone()
        }
    );
    assert_eq!(
        statuses(&workspace),
        [
            ("Copy".to_owned(), ProjectStatus::Open),
            ("Original".to_owned(), ProjectStatus::Available),
        ]
    );
    assert_eq!(
        workspace.open(&original.id).expect("opened").name,
        "Original"
    );
    assert_eq!(workspace.open(&separated.id).expect("opened").name, "Copy");
}

#[test]
fn the_question_about_a_copy_is_answered_once() {
    let dir = temp_dir();
    let workspace = workspace(&dir.path().join("app"));
    let (_original, copy) = original_and_copy(dir.path(), &workspace);
    workspace.add(&copy).expect("asked");
    workspace.separate_copy().expect("separated");
    let before = TreeSnapshot::of(&copy);

    assert_eq!(workspace.separate_copy(), Err(CommandError::NotFound));
    before.assert_unchanged(&copy);
}

#[test]
fn a_new_add_drops_the_unanswered_question() {
    let dir = temp_dir();
    let workspace = workspace(&dir.path().join("app"));
    let (_original, copy) = original_and_copy(dir.path(), &workspace);
    workspace.add(&copy).expect("asked");
    let other = project(dir.path(), "Other", current(Kind::Project));
    added(&workspace, &other.root);
    let before = TreeSnapshot::of(&copy);

    assert_eq!(workspace.separate_copy(), Err(CommandError::NotFound));
    before.assert_unchanged(&copy);
    assert_eq!(workspace.list().expect("list").len(), 2);
}

#[test]
fn without_a_question_nothing_is_separated() {
    let dir = temp_dir();
    let workspace = workspace(&dir.path().join("app"));

    assert_eq!(workspace.separate_copy(), Err(CommandError::NotFound));
}

fn save_startup(app_dir: &Path, startup: StartWith) {
    let mut conn =
        db::open(&app_dir.join("app.db"), Kind::App, db::OpenMode::Existing).expect("app.db");
    let settings = Settings {
        startup,
        ..stored::load(&conn).expect("settings").settings
    };
    stored::save(&mut conn, &settings).expect("save");
}

#[test]
fn with_the_project_list_at_start_no_project_reopens() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let fixture = project(dir.path(), "Garden", current(Kind::Project));
    added(&workspace(&app_dir), &fixture.root);
    save_startup(&app_dir, StartWith::ProjectList);
    let before = TreeSnapshot::of(&fixture.root);

    let restarted = workspace(&app_dir);

    assert_eq!(restarted.current(), Ok(CurrentProject::None));
    assert_eq!(
        statuses(&restarted),
        [("Garden".to_owned(), ProjectStatus::Available)]
    );
    before.assert_unchanged(&fixture.root);
    // Opening it by hand still works, and the next start with the default reopens it.
    restarted.open(&fixture.id).expect("opened");
    save_startup(&app_dir, StartWith::LastProject);
    assert!(matches!(
        workspace(&app_dir).current(),
        Ok(CurrentProject::Open { .. })
    ));
}

fn backup(app_dir: &Path, name: &str) {
    let dir = app_dir.join(db::BACKUP_DIR);
    std::fs::create_dir_all(&dir).expect("backups");
    std::fs::write(dir.join(name), b"copy").expect("backup");
}

#[test]
fn app_data_info_names_the_folder_backups_and_sync_warnings() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let onedrive = dir.path().join("OneDrive");
    let fixture = project(&onedrive, "Garden", current(Kind::Project));
    let workspace = synced_workspace(&app_dir, &onedrive);
    added(&workspace, &fixture.root);
    for day in 1..=5 {
        backup(&app_dir, &format!("app-v1-2026110{day}T080000Z.db"));
    }
    backup(&app_dir, "notes.txt");

    let info = workspace.data_info().expect("info");

    assert_eq!(
        to_json(&info),
        json!({
            "folder": app_dir.to_string_lossy(),
            "backups": 5,
            "backupBytes": 20,
            "keptBackups": 3,
            "syncWarned": 1,
        })
    );
}

#[test]
fn pruning_keeps_the_newest_three_backups_and_reports_the_rest() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let workspace = workspace(&app_dir);
    workspace.current().expect("app.db exists");
    for day in 1..=5 {
        backup(&app_dir, &format!("app-v1-2026110{day}T080000Z.db"));
    }
    let app_db = Snapshot::of(&app_dir.join("app.db"));

    let info = workspace.prune_backups().expect("pruned");

    assert_eq!(info.backups, 3);
    let mut left: Vec<String> = std::fs::read_dir(app_dir.join(db::BACKUP_DIR))
        .expect("backups")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    left.sort();
    assert_eq!(
        left,
        [
            "app-v1-20261103T080000Z.db",
            "app-v1-20261104T080000Z.db",
            "app-v1-20261105T080000Z.db",
        ]
    );
    app_db.assert_unchanged(&app_dir.join("app.db"));
    assert_eq!(workspace.prune_backups().expect("again").backups, 3);
}

#[test]
fn resetting_sync_warnings_warns_again_at_the_next_open() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let onedrive = dir.path().join("OneDrive");
    let fixture = project(&onedrive, "Garden", current(Kind::Project));
    let workspace = synced_workspace(&app_dir, &onedrive);
    added(&workspace, &fixture.root);

    let info = workspace.reset_sync_warnings().expect("reset");

    assert_eq!(info.sync_warned, 0);
    let reopened = synced_workspace(&app_dir, &onedrive);
    assert_eq!(
        synced_by(&reopened.current().expect("current")),
        Some(SyncTool::OneDrive)
    );
}

#[test]
fn explorer_is_started_by_its_full_path_with_the_folder_quoted() {
    let folder = Path::new(r"C:\Users\A, B\AppData\Local\io.github.greatmightycrow.liurium");
    let command = super::data::explorer(folder).expect("command");

    let program = PathBuf::from(command.get_program());
    assert!(program.is_absolute(), "{}", program.display());
    assert!(program.ends_with("explorer.exe"));
    assert_eq!(
        super::data::quoted(folder),
        Some(format!("\"{}\"", folder.display()))
    );
    assert_eq!(super::data::quoted(Path::new("C:\\a\"b")), None);
}

fn note_paths(view: &notes::NotesView) -> Vec<String> {
    match view {
        notes::NotesView::Ready { notes, .. } => {
            notes.iter().map(|note| note.path.clone()).collect()
        }
        notes::NotesView::NoProject => panic!("no project"),
    }
}

fn write_note(root: &Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    std::fs::write(path, rel).expect("note");
}

#[test]
fn without_an_open_project_the_notes_say_so() {
    let dir = temp_dir();

    let view = workspace(&dir.path().join("app")).notes().expect("notes");

    assert_eq!(to_json(&view), json!({ "state": "noProject" }));
}

#[test]
fn the_open_projects_notes_are_listed_with_size_time_and_skips() {
    let dir = temp_dir();
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    write_note(&garden.root, "Ideas/Plan.md");
    write_note(&garden.root, "README.md");
    write_note(&garden.root, "node_modules/pkg/README.md");
    let workspace = workspace(&dir.path().join("app"));
    added(&workspace, &garden.root);

    let view = workspace.notes().expect("notes");

    let modified = std::fs::metadata(garden.root.join("README.md"))
        .and_then(|metadata| metadata.modified())
        .expect("time")
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after 1970")
        .as_millis();
    let json = to_json(&view);
    assert_eq!(json["state"], "ready");
    assert_eq!(
        json["notes"][1],
        json!({ "path": "README.md", "size": 9, "modifiedMs": modified as u64, "link": "README" })
    );
    assert_eq!(note_paths(&view), ["Ideas/Plan.md", "README.md"]);
    assert_eq!(
        json["skipped"],
        json!({
            "linksOutside": 0,
            "brokenLinks": 0,
            "badNames": 0,
            "unreadable": 0,
            "tooDeep": 0,
            "depthLimit": 64,
        })
    );
    assert_eq!(json["truncated"], false);
    assert_eq!(json["noteLimit"], 100_000);
}

#[test]
fn the_notes_follow_the_open_project() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    let work = project(dir.path(), "Work", current(Kind::Project));
    write_note(&garden.root, "garden.md");
    write_note(&work.root, "work.md");
    let workspace = workspace(&app_dir);
    added(&workspace, &garden.root);
    added(&workspace, &work.root);
    assert_eq!(note_paths(&workspace.notes().expect("notes")), ["work.md"]);

    workspace.open(&garden.id).expect("opened");
    assert_eq!(
        note_paths(&workspace.notes().expect("notes")),
        ["garden.md"]
    );

    workspace.remove(&garden.id).expect("removed");
    assert_eq!(
        workspace.notes().expect("notes"),
        notes::NotesView::NoProject
    );
}

#[test]
fn after_a_restart_the_reopened_projects_notes_are_listed_from_its_cache() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    write_note(&garden.root, "a.md");
    let first = workspace(&app_dir);
    added(&first, &garden.root);
    first.notes().expect("notes");
    drop(first);
    write_note(&garden.root, "b.md");

    let view = workspace(&app_dir).notes().expect("notes");

    assert_eq!(note_paths(&view), ["a.md", "b.md"]);
    assert!(
        app_dir
            .join("cache")
            .join(format!("{}.db", garden.id))
            .is_file()
    );
}

#[test]
fn only_the_newest_walk_counts() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    std::fs::create_dir(&app_dir).expect("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    let work = project(dir.path(), "Work", current(Kind::Project));
    write_note(&work.root, "work.md");
    let root = |folder: &Path| crate::storage::fs::ProjectRoot::open(folder).expect("root");
    let index = notes::NoteIndex::default();

    index.start(app_dir.clone(), garden.id.clone(), root(&garden.root));
    index.start(app_dir.clone(), work.id.clone(), root(&work.root));

    assert_eq!(index.wait(&garden.id), None);
    let view = index.wait(&work.id).expect("work's walk").expect("view");
    assert_eq!(note_paths(&view), ["work.md"]);
    index.clear();
    assert_eq!(index.wait(&work.id), None);
}

pub(super) fn opened_garden(dir: &Path) -> (Workspace, PathBuf) {
    let garden = project(dir, "Garden", current(Kind::Project));
    let workspace = workspace(&dir.join("app"));
    added(&workspace, &garden.root);
    (workspace, garden.root)
}

#[test]
fn a_note_opens_saves_and_reports_its_state_as_json() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::create_dir(root.join("Ideas")).expect("folder");
    std::fs::write(root.join("Ideas/Plan.md"), "a\r\nb").expect("note");

    let opened = workspace.open_note("Ideas/Plan.md", false).expect("open");
    assert_eq!(
        to_json(&opened),
        json!({
            "path": "Ideas/Plan.md",
            "text": "a\r\nb",
            "lineEnding": "crlf",
            "readOnly": null,
            "unsaved": false,
            "conflict": false,
            "gone": false,
            "revision": 0,
        })
    );

    let draft = workspace
        .update_note("Ideas/Plan.md", "a\r\nb\r\nc", false, 0)
        .expect("draft");
    assert_eq!(to_json(&draft), json!("draft"));
    let reopened = workspace
        .open_note("ideas/plan.md", false)
        .expect("same note");
    assert_eq!(reopened.text, "a\r\nb\r\nc");
    assert!(reopened.unsaved);

    let saved = workspace
        .update_note("Ideas/Plan.md", "a\r\nb\r\nc", true, 0)
        .expect("save");
    assert_eq!(to_json(&saved), json!("saved"));
    assert_eq!(
        std::fs::read(root.join("Ideas/Plan.md")).expect("note"),
        b"a\r\nb\r\nc"
    );
    workspace
        .close_note("Ideas/Plan.md", false)
        .expect("closed");
}

#[test]
fn only_note_paths_inside_the_open_project_can_be_opened() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("secret.txt"), "x").expect("file");
    std::fs::create_dir_all(root.join("node_modules")).expect("folder");
    std::fs::write(root.join("node_modules/x.md"), "x").expect("file");
    std::fs::write(dir.path().join("outside.md"), "x").expect("file");

    for path in [
        ".liurium/project.db",
        "secret.txt",
        "node_modules/x.md",
        "../outside.md",
        r"C:\Windows\win.ini",
    ] {
        let error = workspace.open_note(path, false).unwrap_err();
        assert_eq!(error, CommandError::InvalidPath, "{path}");
    }
    assert_eq!(
        workspace.open_note("missing.md", false).unwrap_err(),
        CommandError::NotFound
    );
    assert_eq!(
        workspace.update_note("other.md", "x", true, 0).unwrap_err(),
        CommandError::NotFound
    );
}

#[test]
fn without_a_project_no_note_opens() {
    let dir = temp_dir();
    let workspace = workspace(&dir.path().join("app"));

    assert_eq!(
        workspace.open_note("a.md", false).unwrap_err(),
        CommandError::NoProject
    );
}

#[test]
fn a_conflict_waits_for_the_choice_and_keep_both_moves_to_the_copy() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "mine").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    std::fs::write(root.join("Plan.md"), "theirs, longer").expect("outside");

    let state = workspace
        .update_note("Plan.md", "mine, edited", true, 0)
        .expect("save");
    assert_eq!(state, editor::SaveState::Conflict);
    assert_eq!(
        workspace.close_note("Plan.md", false).unwrap_err(),
        CommandError::Unsaved
    );

    let opened = workspace
        .resolve_note_conflict("Plan.md", editor::ConflictChoice::KeepBoth)
        .expect("keep both");
    assert_eq!(opened.path, "Plan (conflict).md");
    assert!(!opened.conflict);
    assert_eq!(
        std::fs::read_to_string(root.join("Plan.md")).expect("note"),
        "theirs, longer"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("Plan (conflict).md")).expect("copy"),
        "mine, edited"
    );
}

#[test]
fn opening_another_note_or_project_saves_the_draft_first() {
    let dir = temp_dir();
    let app_dir = dir.path().join("app");
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    let work = project(dir.path(), "Work", current(Kind::Project));
    std::fs::write(garden.root.join("a.md"), "a").expect("note");
    std::fs::write(garden.root.join("b.md"), "b").expect("note");
    let workspace = workspace(&app_dir);
    added(&workspace, &work.root);
    added(&workspace, &garden.root);

    workspace.open_note("a.md", false).expect("open");
    workspace
        .update_note("a.md", "a, draft", false, 0)
        .expect("draft");
    workspace.open_note("b.md", false).expect("other note");
    assert_eq!(
        std::fs::read_to_string(garden.root.join("a.md")).expect("a"),
        "a, draft"
    );

    workspace
        .update_note("b.md", "b, draft", false, 0)
        .expect("draft");
    workspace.open(&work.id).expect("other project");
    assert_eq!(
        std::fs::read_to_string(garden.root.join("b.md")).expect("b"),
        "b, draft"
    );
}

#[test]
fn closing_the_window_saves_the_draft_or_reports_what_is_unsaved() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "mine").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    let editor = workspace.editor();
    assert_eq!(editor.save_before_close(), editor::CloseCheck::Clear);

    workspace
        .update_note("Plan.md", "draft", false, 0)
        .expect("draft");
    assert_eq!(editor.save_before_close(), editor::CloseCheck::Clear);
    assert_eq!(
        std::fs::read_to_string(root.join("Plan.md")).expect("note"),
        "draft"
    );

    workspace
        .update_note("Plan.md", "second", false, 0)
        .expect("draft");
    std::fs::write(root.join("Plan.md"), "changed outside").expect("outside");
    assert_eq!(
        editor.save_before_close(),
        editor::CloseCheck::Unsaved(CloseQuestion::Note {
            name: "Plan.md".to_owned(),
            reason: CloseReason::ChangedOutside,
        })
    );
    assert!(editor.keep_both_before_close());
    assert_eq!(
        std::fs::read_to_string(root.join("Plan (conflict).md")).expect("copy"),
        "second"
    );
    assert_eq!(editor.save_before_close(), editor::CloseCheck::Clear);
}

#[test]
fn note_errors_cross_ipc_as_their_own_kinds() {
    assert_eq!(
        to_json(&CommandError::NotUtf8),
        json!({ "kind": "notUtf8" })
    );
    assert_eq!(
        to_json(&CommandError::Unsaved),
        json!({ "kind": "unsaved" })
    );
}

pub(super) fn tree_paths(workspace: &Workspace) -> (Vec<String>, Vec<String>) {
    match workspace.notes().expect("notes") {
        notes::NotesView::Ready {
            notes,
            empty_folders,
            ..
        } => (
            notes.into_iter().map(|note| note.path).collect(),
            empty_folders,
        ),
        notes::NotesView::NoProject => panic!("no project"),
    }
}

#[test]
fn notes_and_folders_are_created_renamed_moved_and_listed_again() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());

    assert_eq!(
        workspace.create_folder("", "Ideas").expect("folder"),
        "Ideas"
    );
    assert_eq!(tree_paths(&workspace).1, ["Ideas"]);
    assert_eq!(
        workspace.create_note("Ideas", "Plan").expect("note"),
        "Ideas/Plan.md"
    );
    assert_eq!(
        std::fs::read(root.join("Ideas/Plan.md")).expect("note"),
        b""
    );
    assert_eq!(
        workspace
            .rename_entry("Ideas/Plan.md", "Roadmap")
            .expect("rename"),
        "Ideas/Roadmap.md"
    );
    workspace.create_folder("", "Archive").expect("folder");
    assert_eq!(
        workspace
            .move_entry("Ideas/Roadmap.md", "Archive")
            .expect("move"),
        "Archive/Roadmap.md"
    );
    assert_eq!(
        workspace
            .rename_entry("Archive", "Old")
            .expect("rename folder"),
        "Old"
    );

    let (notes, empty) = tree_paths(&workspace);
    assert_eq!(notes, ["Old/Roadmap.md"]);
    assert_eq!(empty, ["Ideas"]);
}

#[test]
fn nothing_is_created_or_renamed_over_an_existing_item() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "plan").expect("note");
    std::fs::write(root.join("Other.md"), "other").expect("note");

    assert_eq!(
        workspace.create_note("", "Plan").unwrap_err(),
        CommandError::AlreadyExists
    );
    assert_eq!(
        workspace.rename_entry("Plan.md", "Other").unwrap_err(),
        CommandError::AlreadyExists
    );
    assert_eq!(
        std::fs::read_to_string(root.join("Plan.md")).expect("note"),
        "plan"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("Other.md")).expect("note"),
        "other"
    );
}

#[test]
fn names_and_paths_from_the_page_follow_the_tree_rules() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "plan").expect("note");
    std::fs::write(root.join("code.rs"), "fn main() {}").expect("file");

    for (result, expected) in [
        (
            workspace.create_folder("", "node_modules"),
            CommandError::SkippedName,
        ),
        (
            workspace.create_folder("", ".hidden"),
            CommandError::SkippedName,
        ),
        (
            workspace.create_note(".liurium", "x"),
            CommandError::SkippedName,
        ),
        (
            workspace.create_note("../outside", "x"),
            CommandError::InvalidPath,
        ),
        (
            workspace.rename_entry("Plan.md", "a/b"),
            CommandError::InvalidPath,
        ),
        (
            workspace.rename_entry("code.rs", "code2"),
            CommandError::InvalidPath,
        ),
        (
            workspace.move_entry("Plan.md", "missing"),
            CommandError::NotFound,
        ),
    ] {
        assert_eq!(result.unwrap_err(), expected);
    }
    assert!(workspace.trash_entry("code.rs").is_err());
    assert!(root.join("code.rs").exists());
}

#[test]
fn trashing_moves_into_the_projects_trash_and_closes_the_open_note() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::create_dir(root.join("Ideas")).expect("folder");
    std::fs::write(root.join("Ideas/Plan.md"), "plan").expect("note");
    workspace.open_note("Ideas/Plan.md", false).expect("open");
    workspace
        .update_note("Ideas/Plan.md", "plan, draft", false, 0)
        .expect("draft");

    workspace.trash_entry("Ideas").expect("trash");

    assert!(!root.join("Ideas").exists());
    let trash = root.join(".liurium").join("trash");
    let batch = std::fs::read_dir(&trash)
        .expect("trash")
        .next()
        .expect("one batch")
        .expect("entry")
        .path();
    assert_eq!(
        std::fs::read_to_string(batch.join("Ideas").join("Plan.md")).expect("trashed"),
        "plan, draft",
        "the draft was saved before the move"
    );
    assert_eq!(
        workspace
            .update_note("Ideas/Plan.md", "x", true, 0)
            .unwrap_err(),
        CommandError::NotFound
    );
    assert_eq!(tree_paths(&workspace).0, Vec::<String>::new());
}

#[test]
fn the_open_note_follows_a_rename_of_its_folder_and_keeps_its_draft() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::create_dir(root.join("Ideas")).expect("folder");
    std::fs::write(root.join("Ideas/Plan.md"), "plan").expect("note");
    workspace.open_note("Ideas/Plan.md", false).expect("open");
    workspace
        .update_note("Ideas/Plan.md", "plan, draft", false, 0)
        .expect("draft");

    workspace.rename_entry("Ideas", "Thoughts").expect("rename");

    assert_eq!(
        std::fs::read_to_string(root.join("Thoughts/Plan.md")).expect("moved"),
        "plan, draft"
    );
    let opened = workspace
        .open_note("Thoughts/Plan.md", false)
        .expect("same note");
    assert_eq!(opened.text, "plan, draft");
    workspace
        .update_note("Thoughts/Plan.md", "plan, edited", true, 0)
        .expect("save at the new place");
    assert_eq!(
        std::fs::read_to_string(root.join("Thoughts/Plan.md")).expect("note"),
        "plan, edited"
    );
}

#[test]
fn an_unsolved_conflict_blocks_moving_the_open_note() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "mine").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    std::fs::write(root.join("Plan.md"), "theirs, longer").expect("outside");
    workspace
        .update_note("Plan.md", "mine, edited", true, 0)
        .expect("conflict");

    assert_eq!(
        workspace.rename_entry("Plan.md", "Renamed").unwrap_err(),
        CommandError::Unsaved
    );
    assert_eq!(
        workspace.trash_entry("Plan.md").unwrap_err(),
        CommandError::Unsaved
    );
    assert_eq!(
        std::fs::read_to_string(root.join("Plan.md")).expect("note"),
        "theirs, longer"
    );
}

#[test]
fn the_open_projects_links_are_resolved_against_its_notes() {
    let dir = temp_dir();
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    std::fs::create_dir(garden.root.join("Ideas")).expect("folder");
    std::fs::write(garden.root.join("Ideas/Plan.md"), "plan").expect("note");
    std::fs::write(garden.root.join("Home.md"), "home").expect("note");
    let workspace = workspace(&dir.path().join("app"));
    added(&workspace, &garden.root);

    let found = workspace
        .note_links("Home.md", "See [[Plan#Next]] and [x](Ideas/Missing.md)")
        .expect("links");

    assert_eq!(
        to_json(&found.links),
        json!([
            {
                "from": 4,
                "to": 17,
                "target": { "state": "note", "path": "Ideas/Plan.md", "heading": "Next", "block": null }
            },
            {
                "from": 22,
                "to": 43,
                "target": { "state": "missing", "path": "Ideas/Missing.md" }
            }
        ])
    );
    let notes = match workspace.notes().expect("notes") {
        notes::NotesView::Ready { notes, .. } => notes,
        notes::NotesView::NoProject => panic!("no project"),
    };
    assert_eq!(notes[1].link, "Plan");
}

#[test]
fn backlinks_follow_edits_saved_in_liurium() {
    let dir = temp_dir();
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    std::fs::write(garden.root.join("Plan.md"), "# Plan\n").expect("note");
    std::fs::write(garden.root.join("Home.md"), "nothing\n").expect("note");
    let workspace = workspace(&dir.path().join("app"));
    added(&workspace, &garden.root);
    assert!(
        workspace
            .backlinks("Plan.md")
            .expect("backlinks")
            .is_empty()
    );

    workspace.open_note("Home.md", false).expect("open");
    workspace
        .update_note("Home.md", "now [[Plan]] here\n", true, 0)
        .expect("save");
    let found = workspace.backlinks("Plan.md").expect("backlinks");

    assert_eq!(
        to_json(&found),
        json!([{
            "path": "Home.md",
            "links": [{ "offset": 4, "line": "now [[Plan]] here", "from": 4, "to": 12 }]
        }])
    );
    assert_eq!(
        workspace.backlinks(".liurium/x.md").unwrap_err(),
        CommandError::InvalidPath
    );
}

#[test]
fn tags_from_text_and_front_matter_are_listed_per_project_and_follow_edits() {
    let dir = temp_dir();
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    std::fs::write(
        garden.root.join("Plan.md"),
        "---\ntags: [Project, idee]\naliases: [Roadmap]\n---\n# Plan #project/sub\n",
    )
    .expect("note");
    std::fs::write(garden.root.join("Home.md"), "#idee and [[Roadmap]]\n").expect("note");
    let workspace = workspace(&dir.path().join("app"));
    added(&workspace, &garden.root);

    assert_eq!(
        to_json(&workspace.project_tags().expect("tags")),
        json!([
            { "tag": "idee", "notes": ["Home.md", "Plan.md"] },
            { "tag": "Project", "notes": ["Plan.md"] },
            { "tag": "project/sub", "notes": ["Plan.md"] },
        ])
    );
    let marks = workspace
        .note_links("Home.md", "#idee and [[Roadmap]]\n")
        .expect("marks");
    assert_eq!(
        to_json(&marks),
        json!({
            "links": [{
                "from": 10, "to": 21,
                "target": { "state": "note", "path": "Plan.md", "heading": null, "block": null }
            }],
            "images": [],
            "math": [],
            "tags": [{ "from": 0, "to": 5, "tag": "idee" }],
            "frontTags": [],
            "properties": { "state": "none" },
        })
    );

    workspace.open_note("Home.md", false).expect("open");
    workspace
        .update_note("Home.md", "#neu only\n", true, 0)
        .expect("save");
    let tags: Vec<String> = workspace
        .project_tags()
        .expect("tags")
        .into_iter()
        .map(|group| group.tag)
        .collect();
    assert_eq!(tags, ["idee", "neu", "Project", "project/sub"]);
}

#[test]
fn note_marks_carry_the_properties_and_their_range_in_the_editors_units() {
    use crate::commands::properties::NoteProperties;
    use crate::domain::notes::links::NoteSet;

    let text = "---\ntitle: Grüße 😀\n---\nBody";
    let marks = crate::commands::links::note_links_in(
        "Home.md",
        text,
        &NoteSet::with_aliases(std::iter::empty(), &[]),
        &crate::domain::notes::images::ImageSet::default(),
        "p",
    )
    .expect("marks");
    let NoteProperties::Fields { from, to, fields } = marks.properties else {
        panic!("fields: {:?}", marks.properties);
    };
    assert_eq!((from, to), (0, 24));
    assert_eq!(fields[0].name, "title");
    assert_eq!(
        fields[0].value,
        crate::domain::notes::properties::Value::Text {
            text: "Grüße 😀".to_owned()
        }
    );
}

#[test]
fn edits_answer_with_the_new_text_and_a_kind_the_page_can_explain() {
    use crate::commands::properties::edit_property_in;
    use crate::domain::notes::properties::{Edit, Value};

    let set = |name: &str, value: Value| Edit::Set {
        name: name.to_owned(),
        value,
    };
    assert_eq!(
        edit_property_in("Body", &set("a", Value::Empty)).as_deref(),
        Ok("---\na:\n---\nBody")
    );
    assert_eq!(
        edit_property_in("Body", &set("a:b", Value::Empty)),
        Err(CommandError::InvalidName)
    );
    assert_eq!(
        edit_property_in(
            "---\na: 1\nb: 2\n---\n",
            &Edit::Rename {
                name: "a".to_owned(),
                to: "b".to_owned()
            }
        ),
        Err(CommandError::AlreadyExists)
    );
    assert_eq!(
        edit_property_in(
            "Body",
            &set(
                "tags",
                Value::List {
                    items: vec!["two words".to_owned()]
                }
            )
        ),
        Err(CommandError::InvalidTag)
    );
    assert_eq!(
        edit_property_in("---\nbad: [\n---\n", &set("a", Value::Empty)),
        Err(CommandError::PropertyRefused)
    );
    let huge = "x".repeat(11 * 1024 * 1024);
    assert!(matches!(
        edit_property_in(&huge, &set("a", Value::Empty)),
        Err(CommandError::TooLarge { .. })
    ));
}

// Changes outside through a real watcher on a real folder (M3-008). A report takes a
// moment, so these wait for the page's signal, with room for a slow runner.

const REPORT_WAIT: Duration = Duration::from_secs(20);

/// Waits until no change has been signaled for a while and returns the count.
fn settled(workspace: &Workspace) -> u64 {
    let mut seen = workspace
        .changes()
        .wait(u64::MAX, Duration::ZERO)
        .expect("count");
    loop {
        let next = workspace
            .changes()
            .wait(seen, Duration::from_millis(1200))
            .expect("count");
        if next == seen {
            return seen;
        }
        seen = next;
    }
}

fn signaled(workspace: &Workspace, seen: u64) -> u64 {
    let next = workspace.changes().wait(seen, REPORT_WAIT).expect("count");
    assert_ne!(next, seen, "no signal after a change outside");
    next
}

fn listed(workspace: &Workspace) -> Vec<String> {
    note_paths(&workspace.notes().expect("notes"))
}

#[test]
fn a_note_made_outside_reaches_the_list_and_the_page_is_told() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    assert!(listed(&workspace).is_empty());
    let seen = settled(&workspace);

    std::fs::write(root.join("New.md"), "new").expect("note");

    signaled(&workspace, seen);
    assert_eq!(listed(&workspace), ["New.md"]);
}

#[test]
fn liuriums_own_saves_and_its_database_do_not_tell_the_page() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "one").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    let seen = settled(&workspace);

    workspace
        .update_note("Plan.md", "two", true, 0)
        .expect("save");
    std::fs::write(root.join(".liurium/other"), "x").expect("file");

    assert_eq!(settled(&workspace), seen);
}

#[test]
fn an_open_note_changed_outside_reloads_after_the_signal() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "one").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    let seen = settled(&workspace);

    std::fs::write(root.join("Plan.md"), "from outside").expect("change");
    signaled(&workspace, seen);

    let check = workspace.reconcile_note("Plan.md").expect("look");
    assert_eq!(check.outcome, editor::NoteOutcome::Reloaded);
    assert_eq!(check.note.text, "from outside");
    assert_eq!(check.note.revision, 1);
}

#[test]
fn an_open_note_renamed_outside_follows_with_its_unsaved_text() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "one").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    workspace
        .update_note("Plan.md", "mine", false, 0)
        .expect("draft");
    let seen = settled(&workspace);

    std::fs::rename(root.join("Plan.md"), root.join("Moved.md")).expect("rename");
    signaled(&workspace, seen);

    let check = workspace.reconcile_note("Plan.md").expect("look");
    assert_eq!(check.outcome, editor::NoteOutcome::Moved);
    assert_eq!(check.note.path, "Moved.md");
    assert_eq!(check.note.text, "mine");
    assert!(check.note.unsaved);
    assert_eq!(listed(&workspace), ["Moved.md"]);
}

#[test]
fn an_open_note_deleted_outside_stays_open_and_can_be_dropped() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "one").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    workspace
        .update_note("Plan.md", "mine", false, 0)
        .expect("draft");
    let seen = settled(&workspace);

    std::fs::remove_file(root.join("Plan.md")).expect("delete");
    signaled(&workspace, seen);

    let check = workspace.reconcile_note("Plan.md").expect("look");
    assert_eq!(check.outcome, editor::NoteOutcome::Gone);
    assert!(check.note.gone);
    assert_eq!(check.note.text, "mine");
    assert_eq!(
        workspace.update_note("Plan.md", "more", true, 0),
        Ok(editor::SaveState::Gone)
    );
    assert_eq!(
        workspace.close_note("Plan.md", false),
        Err(CommandError::Unsaved)
    );
    workspace.close_note("Plan.md", true).expect("dropped");
    assert!(!root.join("Plan.md").exists());
}

#[test]
fn the_check_at_focus_finds_changes_without_a_watcher_and_only_so_often() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    assert!(listed(&workspace).is_empty());
    workspace.stop_watching();
    let seen = settled(&workspace);

    std::fs::write(root.join("New.md"), "new").expect("note");
    workspace.check_note_changes().expect("check");
    let next = signaled(&workspace, seen);
    assert_eq!(listed(&workspace), ["New.md"]);

    // Clicking back at once does not look again.
    std::fs::write(root.join("Second.md"), "new").expect("note");
    workspace.check_note_changes().expect("check");
    assert_eq!(
        workspace
            .changes()
            .wait(next, Duration::from_millis(300))
            .ok(),
        Some(next)
    );
}

// The question when the window closes (M3-016).

fn waiting_question(workspace: &Workspace) -> u64 {
    workspace.close_questions().ask(CloseQuestion::Note {
        name: "Plan.md".to_owned(),
        reason: CloseReason::ChangedOutside,
    })
}

#[test]
fn an_answer_without_a_question_can_neither_close_nor_drop_text() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "one").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    workspace
        .update_note("Plan.md", "mine", false, 0)
        .expect("draft");

    for choice in [
        CloseChoice::Shown,
        CloseChoice::KeepBoth,
        CloseChoice::Discard,
        CloseChoice::Stay,
    ] {
        assert_eq!(
            workspace.answer_close_question(choice),
            Ok(CloseOutcome::Stays)
        );
    }

    let note = workspace.open_note("Plan.md", false).expect("open");
    assert_eq!(note.text, "mine");
    assert!(note.unsaved);
    assert!(!root.join("Plan (conflict).md").exists());
}

#[test]
fn cancel_ends_the_question_and_keeps_the_text() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "one").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    workspace
        .update_note("Plan.md", "mine", false, 0)
        .expect("draft");
    waiting_question(&workspace);

    assert_eq!(
        workspace.answer_close_question(CloseChoice::Stay),
        Ok(CloseOutcome::Stays)
    );
    // Asked once: a later answer finds no question.
    assert_eq!(
        workspace.answer_close_question(CloseChoice::Discard),
        Ok(CloseOutcome::Stays)
    );
    assert!(workspace.open_note("Plan.md", false).expect("open").unsaved);
}

#[test]
fn close_without_saving_drops_the_text_and_closes() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "one").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    workspace
        .update_note("Plan.md", "mine", false, 0)
        .expect("draft");
    waiting_question(&workspace);

    assert_eq!(
        workspace.answer_close_question(CloseChoice::Discard),
        Ok(CloseOutcome::Closes)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("Plan.md")).expect("note"),
        "one"
    );
    assert_eq!(
        workspace.editor().save_before_close(),
        editor::CloseCheck::Clear
    );
}

#[test]
fn keep_both_writes_a_copy_and_closes_and_a_deleted_note_stays_deleted() {
    let dir = temp_dir();
    let (workspace, root) = opened_garden(dir.path());
    std::fs::write(root.join("Plan.md"), "one").expect("note");
    workspace.open_note("Plan.md", false).expect("open");
    workspace
        .update_note("Plan.md", "mine", false, 0)
        .expect("draft");
    std::fs::remove_file(root.join("Plan.md")).expect("delete");
    assert_eq!(
        workspace.editor().save_before_close(),
        editor::CloseCheck::Unsaved(CloseQuestion::Note {
            name: "Plan.md".to_owned(),
            reason: CloseReason::DeletedOutside,
        })
    );
    waiting_question(&workspace);

    assert_eq!(
        workspace.answer_close_question(CloseChoice::KeepBoth),
        Ok(CloseOutcome::Closes)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("Plan (conflict).md")).expect("copy"),
        "mine"
    );
    assert!(!root.join("Plan.md").exists());
}

#[test]
fn a_shown_question_is_not_taken_by_the_timer() {
    let dir = temp_dir();
    let (workspace, _root) = opened_garden(dir.path());
    let asked = waiting_question(&workspace);

    assert_eq!(
        workspace.answer_close_question(CloseChoice::Shown),
        Ok(CloseOutcome::Stays)
    );

    assert!(!workspace.close_questions().take_unshown(asked));
    // Closing again must be shown again, or the page has stopped answering.
    let again = waiting_question(&workspace);
    assert!(workspace.close_questions().take_unshown(again));
}

// External links (M3-012).

#[test]
fn external_links_reach_the_page_with_their_place_in_utf16_and_their_address() {
    let set = crate::domain::notes::links::NoteSet::with_aliases(["Plan.md".to_owned()], &[]);
    let marks = links::note_links_in(
        "Plan.md",
        "äö [[Plan]] [b](https://example.org) #tag [www.a.example](https://b.example)",
        &set,
        &crate::domain::notes::images::ImageSet::default(),
        "p",
    )
    .expect("marks");
    assert_eq!(marks.tags.len(), 1);
    let found: Vec<_> = marks
        .links
        .iter()
        .filter(|link| matches!(link.target, links::LinkTarget::External { .. }))
        .collect();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].from, 12);
    assert_eq!(
        to_json(found[0]),
        json!({
            "from": 12,
            "to": 36,
            "target": { "state": "external", "address": "https://example.org/", "claims": null },
        })
    );
    assert!(matches!(
        &found[1].target,
        links::LinkTarget::External { claims: Some(claims), .. } if claims == "www.a.example"
    ));
}

#[test]
fn the_open_command_refuses_what_a_note_could_not_link_to() {
    for address in [
        "javascript:alert(1)",
        "file:///C:/Windows/system32/calc.exe",
        "C:\\Windows\\system32\\calc.exe",
        "https://u:p@example.org",
        "mailto:a@example.org?attach=C:/s",
    ] {
        assert_eq!(
            links::open_external(address),
            Err(CommandError::LinkRefused),
            "{address}"
        );
    }
}

#[test]
fn search_finds_notes_of_the_open_project_and_every_project_by_name() {
    let dir = temp_dir();
    let garden = project(dir.path(), "Garden plans", current(Kind::Project));
    let other = project(dir.path(), "Kitchen", current(Kind::Project));
    std::fs::write(garden.root.join("Plan.md"), "# Plan\n").expect("note");
    std::fs::write(garden.root.join("Home.md"), "the garden needs water\n").expect("note");
    let workspace = workspace(&dir.path().join("app"));
    added(&workspace, &other.root);
    added(&workspace, &garden.root);

    let found = workspace.search("garden").expect("search");

    assert_eq!(
        to_json(&found),
        json!({
            "notes": [{
                "path": "Home.md",
                "excerpt": { "offset": 4, "line": "the garden needs water", "from": 4, "to": 10 }
            }],
            "projects": [{ "id": garden.id, "name": "Garden plans", "open": true }],
            "shortWords": false
        })
    );
    let kitchen = workspace.search("kitch").expect("search");
    assert_eq!(kitchen.projects[0].name, "Kitchen");
    assert!(!kitchen.projects[0].open);
    assert!(kitchen.notes.is_empty());
    assert!(workspace.search("pl").expect("search").short_words);
    assert_eq!(workspace.search("   ").expect("search").notes, []);
}

#[test]
fn search_finds_a_note_saved_in_liurium_at_once() {
    let dir = temp_dir();
    let garden = project(dir.path(), "Garden", current(Kind::Project));
    std::fs::write(garden.root.join("Home.md"), "nothing\n").expect("note");
    let workspace = workspace(&dir.path().join("app"));
    added(&workspace, &garden.root);
    assert!(
        workspace
            .search("tomatoes")
            .expect("search")
            .notes
            .is_empty()
    );

    workspace.open_note("Home.md", false).expect("open");
    workspace
        .update_note("Home.md", "plant tomatoes\n", true, 0)
        .expect("save");

    let found = workspace.search("tomatoes").expect("search");
    assert_eq!(found.notes[0].path, "Home.md");
}

#[test]
fn without_an_open_project_search_finds_only_projects() {
    let dir = temp_dir();
    let workspace = workspace(&dir.path().join("app"));

    let found = workspace.search("anything").expect("search");

    assert!(found.notes.is_empty());
    assert!(found.projects.is_empty());
}
