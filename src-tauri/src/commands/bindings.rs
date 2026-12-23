//! The TypeScript types in `src/lib/ipc/bindings` are generated from the Rust types
//! (ts-rs, ADR-0018). This test fails when the files differ from what the Rust types
//! produce. With `UPDATE_BINDINGS` set, it rewrites them instead.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use ts_rs::{Config, TS};

use super::agents::{AgentProgram, AgentStatus, BlockedPaths};
use super::closing::{CloseChoice, CloseOutcome, CloseQuestion, CloseReason};
use super::data::AppDataInfo;
use super::editor::{
    ConflictChoice, NoteCheck, NoteLineEnding, NoteOutcome, NoteReadOnly, OpenedNote, SaveState,
};
use super::links::{
    BacklinkLine, BacklinkSource, ImageSource, LinkCandidate, LinkTarget, NoteImage, NoteLink,
    NoteMarks, NoteMath, NoteTag, TagNotes,
};
use super::meeting::{MeetingAgent, MeetingView};
use super::meeting_work::ChatRoom;
use super::note_trash::{EmptiedTrash, NotesTrash, RestoreOutcome, TrashedNote};
use super::notes::{NoteEntry, NotesView, SkippedNotes};
use super::projects::{AddOutcome, CurrentProject, ProjectEntry, ProjectInfo, ProjectStatus};
use super::properties::{NoteProperties, PropertyField, PropertyKindChoice};
use super::search::{NoteHit, ProjectHit, SearchExcerpt, SearchResults};
use super::sessions::{
    SessionAnswer, SessionChangedFile, SessionEntry, SessionHunk, SessionInfo, SessionLevel,
    SessionLine, SessionLineKind, SessionList, SessionLook, SessionOutcome, SessionPhase,
    SessionQuestion, SessionRefusal, SessionStart, SessionView, SessionWritten,
};
use super::settings::SettingsView;
use super::task_export::TaskExport;
use super::{AppInfo, CommandError, DataStatus};
use crate::agents::{AgentProvider, Availability};
use crate::domain::dashboard::{DashboardLayout, DashboardLayoutView, WidgetPlace};
use crate::domain::notes::graph::{GraphEdge, GraphNode, NoteGraph};
use crate::domain::notes::properties::{Edit, Value};
use crate::domain::projects::{
    PropertyKind,
    posts::{AgentChange, ChangeKind, Post, PostAuthor, PostKind, TaskName, Thread},
    tasks::{Board, BoardColumn, Priority, Task, TaskDetail, TaskFields},
};
use crate::domain::settings::{SettingKey, Settings, StartWith, Zoom};
use crate::domain::sync::SyncTool;
use crate::frame::FrameStyle;
use crate::theme::{Mode, ThemeChoice};

fn output<T: TS + 'static>(config: &Config) -> (PathBuf, String) {
    (
        T::output_path().expect("`export_to` is set"),
        T::export_to_string(config).expect("exportable type"),
    )
}

#[test]
fn typescript_bindings_match_the_rust_types() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/ipc/bindings");
    let config = Config::new();
    let expected = [
        output::<AppInfo>(&config),
        output::<DataStatus>(&config),
        output::<CommandError>(&config),
        output::<SyncTool>(&config),
        output::<ProjectInfo>(&config),
        output::<AddOutcome>(&config),
        output::<CurrentProject>(&config),
        output::<ProjectStatus>(&config),
        output::<ProjectEntry>(&config),
        output::<ThemeChoice>(&config),
        output::<Mode>(&config),
        output::<FrameStyle>(&config),
        output::<Settings>(&config),
        output::<SettingKey>(&config),
        output::<SettingsView>(&config),
        output::<StartWith>(&config),
        output::<Zoom>(&config),
        output::<DashboardLayout>(&config),
        output::<DashboardLayoutView>(&config),
        output::<WidgetPlace>(&config),
        output::<AppDataInfo>(&config),
        output::<NoteEntry>(&config),
        output::<SkippedNotes>(&config),
        output::<NotesView>(&config),
        output::<TrashedNote>(&config),
        output::<NotesTrash>(&config),
        output::<RestoreOutcome>(&config),
        output::<EmptiedTrash>(&config),
        output::<OpenedNote>(&config),
        output::<NoteLineEnding>(&config),
        output::<NoteReadOnly>(&config),
        output::<SaveState>(&config),
        output::<ConflictChoice>(&config),
        output::<NoteCheck>(&config),
        output::<NoteOutcome>(&config),
        output::<CloseChoice>(&config),
        output::<CloseOutcome>(&config),
        output::<CloseQuestion>(&config),
        output::<CloseReason>(&config),
        output::<NoteLink>(&config),
        output::<LinkTarget>(&config),
        output::<LinkCandidate>(&config),
        output::<BacklinkSource>(&config),
        output::<BacklinkLine>(&config),
        output::<NoteMarks>(&config),
        output::<NoteImage>(&config),
        output::<NoteMath>(&config),
        output::<ImageSource>(&config),
        output::<NoteTag>(&config),
        output::<TagNotes>(&config),
        output::<NoteGraph>(&config),
        output::<GraphNode>(&config),
        output::<GraphEdge>(&config),
        output::<NoteProperties>(&config),
        output::<PropertyField>(&config),
        output::<PropertyKindChoice>(&config),
        output::<Value>(&config),
        output::<PropertyKind>(&config),
        output::<Edit>(&config),
        output::<SearchResults>(&config),
        output::<NoteHit>(&config),
        output::<SearchExcerpt>(&config),
        output::<ProjectHit>(&config),
        output::<Board>(&config),
        output::<BoardColumn>(&config),
        output::<Task>(&config),
        output::<TaskDetail>(&config),
        output::<TaskExport>(&config),
        output::<TaskFields>(&config),
        output::<TaskName>(&config),
        output::<Post>(&config),
        output::<PostKind>(&config),
        output::<PostAuthor>(&config),
        output::<AgentChange>(&config),
        output::<ChangeKind>(&config),
        output::<ChatRoom>(&config),
        output::<Thread>(&config),
        output::<Priority>(&config),
        output::<AgentStatus>(&config),
        output::<AgentProgram>(&config),
        output::<BlockedPaths>(&config),
        output::<SessionStart>(&config),
        output::<SessionPhase>(&config),
        output::<SessionInfo>(&config),
        output::<SessionList>(&config),
        output::<SessionLook>(&config),
        output::<SessionOutcome>(&config),
        output::<SessionEntry>(&config),
        output::<SessionLevel>(&config),
        output::<SessionAnswer>(&config),
        output::<SessionRefusal>(&config),
        output::<SessionWritten>(&config),
        output::<SessionLineKind>(&config),
        output::<SessionLine>(&config),
        output::<SessionHunk>(&config),
        output::<SessionQuestion>(&config),
        output::<SessionChangedFile>(&config),
        output::<SessionView>(&config),
        output::<MeetingAgent>(&config),
        output::<MeetingView>(&config),
        output::<AgentProvider>(&config),
        output::<Availability>(&config),
    ];
    let update = std::env::var_os("UPDATE_BINDINGS").is_some();

    let mut stale = Vec::new();
    for (name, content) in &expected {
        let path = dir.join(name);
        if fs::read_to_string(&path).ok().as_deref() != Some(content.as_str()) {
            if update {
                fs::create_dir_all(&dir).expect("bindings folder");
                fs::write(&path, content).expect("write binding");
            } else {
                stale.push(name.clone());
            }
        }
    }
    assert!(
        stale.is_empty(),
        "outdated TypeScript bindings {stale:?}; set UPDATE_BINDINGS=1 and run `cargo test bindings`"
    );

    // A type removed from Rust must not leave its file behind.
    let known: BTreeSet<PathBuf> = expected.into_iter().map(|(name, _)| name).collect();
    let present: BTreeSet<PathBuf> = fs::read_dir(&dir)
        .expect("bindings folder")
        .map(|entry| PathBuf::from(entry.expect("entry").file_name()))
        .collect();
    assert_eq!(present, known, "files in {}", dir.display());
}
