import { invoke, type InvokeArgs } from "@tauri-apps/api/core";
import type { AddOutcome } from "./bindings/AddOutcome";
import type { AgentProgram } from "./bindings/AgentProgram";
import type { AgentStatus } from "./bindings/AgentStatus";
import type { AppDataInfo } from "./bindings/AppDataInfo";
import type { AppInfo } from "./bindings/AppInfo";
import type { CurrentProject } from "./bindings/CurrentProject";
import type { ConflictChoice } from "./bindings/ConflictChoice";
import type { BacklinkSource } from "./bindings/BacklinkSource";
import type { NoteLink } from "./bindings/NoteLink";
import type { NoteMarks } from "./bindings/NoteMarks";
import type { NoteProperties } from "./bindings/NoteProperties";
import type { Edit as PropertyEdit } from "./bindings/PropertyEdit";
import type { PropertyField } from "./bindings/PropertyField";
import type { PropertyKind } from "./bindings/PropertyKind";
import type { Board } from "./bindings/Board";
import type { SearchResults } from "./bindings/SearchResults";
import type { Task } from "./bindings/Task";
import type { TaskDetail } from "./bindings/TaskDetail";
import type { TaskExport } from "./bindings/TaskExport";
import type { TaskFields } from "./bindings/TaskFields";
import type { PropertyKindChoice } from "./bindings/PropertyKindChoice";
import type { Value as PropertyValue } from "./bindings/PropertyValue";
import type { TagNotes } from "./bindings/TagNotes";
import type { ChatRoom } from "./bindings/ChatRoom";
import type { BlockedPaths } from "./bindings/BlockedPaths";
import type { MeetingView } from "./bindings/MeetingView";
import type { SessionAnswer } from "./bindings/SessionAnswer";
import type { SessionLevel } from "./bindings/SessionLevel";
import type { SessionList } from "./bindings/SessionList";
import type { SessionStart } from "./bindings/SessionStart";
import type { SessionView } from "./bindings/SessionView";
import type { Post } from "./bindings/Post";
import type { NoteGraph } from "./bindings/NoteGraph";
import type { NotesView } from "./bindings/NotesView";
import type { NotesTrash } from "./bindings/NotesTrash";
import type { RestoreOutcome } from "./bindings/RestoreOutcome";
import type { EmptiedTrash } from "./bindings/EmptiedTrash";
import type { CloseChoice } from "./bindings/CloseChoice";
import type { CloseOutcome } from "./bindings/CloseOutcome";
import type { CloseQuestion } from "./bindings/CloseQuestion";
import type { CloseReason } from "./bindings/CloseReason";
import type { NoteCheck } from "./bindings/NoteCheck";
import type { OpenedNote } from "./bindings/OpenedNote";
import type { SaveState } from "./bindings/SaveState";
import type { ProjectEntry } from "./bindings/ProjectEntry";
import type { ProjectInfo } from "./bindings/ProjectInfo";
import type { ProjectStatus } from "./bindings/ProjectStatus";
import type { DashboardLayout } from "./bindings/DashboardLayout";
import type { DashboardLayoutView } from "./bindings/DashboardLayoutView";
import type { Settings } from "./bindings/Settings";
import type { SettingsView } from "./bindings/SettingsView";
import { toCommandFailure } from "./errors";

export type {
  AddOutcome,
  AppDataInfo,
  AppInfo,
  ConflictChoice,
  CurrentProject,
  DashboardLayout,
  DashboardLayoutView,
  NoteLink,
  NoteMarks,
  NoteProperties,
  PropertyEdit,
  PropertyField,
  PropertyKind,
  PropertyKindChoice,
  PropertyValue,
  NotesView,
  CloseChoice,
  CloseOutcome,
  CloseQuestion,
  CloseReason,
  NoteCheck,
  OpenedNote,
  ProjectEntry,
  ProjectInfo,
  ProjectStatus,
  SaveState,
  Settings,
  SettingsView,
  TagNotes,
};
export type { AgentProgram } from "./bindings/AgentProgram";
export type { AgentProvider } from "./bindings/AgentProvider";
export type { Availability as AgentAvailability } from "./bindings/AgentAvailability";
export type { AgentStatus } from "./bindings/AgentStatus";
export type { BlockedPaths } from "./bindings/BlockedPaths";
export type { DataStatus } from "./bindings/DataStatus";
export type { AgentChange } from "./bindings/AgentChange";
export type { ChatRoom } from "./bindings/ChatRoom";
export type { MeetingAgent } from "./bindings/MeetingAgent";
export type { MeetingView } from "./bindings/MeetingView";
export type { Post } from "./bindings/Post";
export type { PostKind } from "./bindings/PostKind";
export type { SessionAnswer } from "./bindings/SessionAnswer";
export type { SessionChangedFile } from "./bindings/SessionChangedFile";
export type { SessionEntry } from "./bindings/SessionEntry";
export type { SessionHunk } from "./bindings/SessionHunk";
export type { SessionLevel } from "./bindings/SessionLevel";
export type { SessionLine } from "./bindings/SessionLine";
export type { SessionQuestion } from "./bindings/SessionQuestion";
export type { SessionRefusal } from "./bindings/SessionRefusal";
export type { SessionWritten } from "./bindings/SessionWritten";
export type { SessionInfo } from "./bindings/SessionInfo";
export type { SessionList } from "./bindings/SessionList";
export type { SessionLook } from "./bindings/SessionLook";
export type { SessionPhase } from "./bindings/SessionPhase";
export type { SessionStart } from "./bindings/SessionStart";
export type { SessionView } from "./bindings/SessionView";
export type { TaskName } from "./bindings/TaskName";
export type { Thread } from "./bindings/Thread";
export type { FrameStyle } from "./bindings/FrameStyle";
export type { Mode } from "./bindings/Mode";
export type { BacklinkLine } from "./bindings/BacklinkLine";
export type { BacklinkSource } from "./bindings/BacklinkSource";
export type { GraphEdge } from "./bindings/GraphEdge";
export type { GraphNode } from "./bindings/GraphNode";
export type { NoteGraph } from "./bindings/NoteGraph";
export type { NoteHit } from "./bindings/NoteHit";
export type { ProjectHit } from "./bindings/ProjectHit";
export type { SearchExcerpt } from "./bindings/SearchExcerpt";
export type { Board } from "./bindings/Board";
export type { BoardColumn } from "./bindings/BoardColumn";
export type { SearchResults } from "./bindings/SearchResults";
export type { Task } from "./bindings/Task";
export type { TaskDetail } from "./bindings/TaskDetail";
export type { TaskExport } from "./bindings/TaskExport";
export type { TaskFields } from "./bindings/TaskFields";
export type { Priority as TaskPriority } from "./bindings/TaskPriority";
export type { LinkCandidate } from "./bindings/LinkCandidate";
export type { LinkTarget } from "./bindings/LinkTarget";
export type { ImageSource } from "./bindings/ImageSource";
export type { NoteImage } from "./bindings/NoteImage";
export type { NoteMath } from "./bindings/NoteMath";
export type { NoteEntry } from "./bindings/NoteEntry";
export type { NoteLineEnding } from "./bindings/NoteLineEnding";
export type { NoteReadOnly } from "./bindings/NoteReadOnly";
export type { NoteTag } from "./bindings/NoteTag";
export type { SettingKey } from "./bindings/SettingKey";
export type { SkippedNotes } from "./bindings/SkippedNotes";
export type { StartWith } from "./bindings/StartWith";
export type { SyncTool } from "./bindings/SyncTool";
export type { ThemeChoice } from "./bindings/ThemeChoice";
export type { Zoom } from "./bindings/Zoom";
export type { WidgetPlace } from "./bindings/WidgetPlace";

// One function per Rust command (src-tauri/src/commands). Each command also needs
// its permission in src-tauri/capabilities/default.json (Security Model, ADR-0018).
// A failed command rejects with a CommandFailure.

export function getAppInfo(): Promise<AppInfo> {
  return call("app_info");
}

/** The open project; on the first call, Rust reopens the one from the last run. */
export function getCurrentProject(): Promise<CurrentProject> {
  return call("current_project");
}

/** Rust shows the folder dialog; `null` when the user cancels it. A copy of a listed
 *  project is not added: Rust keeps it for `separateProjectCopy` (M2-011). */
export function addProject(): Promise<AddOutcome | null> {
  return call("add_project");
}

/** Gives the copy found by the last `addProject` its own identity and opens it. */
export function separateProjectCopy(): Promise<ProjectInfo> {
  return call("separate_project_copy");
}

/** All known projects, the most recently opened first. */
export function listProjects(): Promise<ProjectEntry[]> {
  return call("list_projects");
}

/** Makes the project the open one; the one open before closes. */
export function openProject(id: string): Promise<ProjectInfo> {
  return call("open_project", { id });
}

/** Renames the project in its folder, so the name travels with it. */
export function renameProject(id: string, name: string): Promise<void> {
  return call("rename_project", { id, name });
}

/** Removes the project from the list; its folder stays as it is. */
export function removeProject(id: string): Promise<void> {
  return call("remove_project", { id });
}

/** Rust shows the folder dialog to find a moved project; `null` when cancelled. */
export function locateProject(id: string): Promise<ProjectInfo | null> {
  return call("locate_project", { id });
}

export function getSettings(): Promise<SettingsView> {
  return call("get_settings");
}

/** Saves, then Rust changes the window's icon, background, mode, and zoom at once. */
export function updateSettings(settings: Settings): Promise<SettingsView> {
  return call("update_settings", { settings });
}

/** The dashboard's arrangement (M4-007); none stored means the page's own order. */
export function getDashboardLayout(): Promise<DashboardLayoutView> {
  return call("get_dashboard_layout");
}

export function setDashboardLayout(layout: DashboardLayout): Promise<void> {
  return call("set_dashboard_layout", { layout });
}

/** Closes Liurium and starts it again, so a new window frame applies. */
export function restartApp(): Promise<void> {
  return call("restart_app");
}

/** Where Liurium keeps its own data, its backup copies, and the sync warnings. */
export function getAppDataInfo(): Promise<AppDataInfo> {
  return call("app_data_info");
}

/** Rust opens the app data folder in Explorer; the page cannot name another path. */
export function openAppDataFolder(): Promise<void> {
  return call("open_app_data_folder");
}

/** Deletes all but the newest backup copies; ask the user first. */
export function pruneBackups(): Promise<AppDataInfo> {
  return call("prune_backups");
}

/** Every project shows its sync-folder warning once more. */
export function resetSyncWarnings(): Promise<AppDataInfo> {
  return call("reset_sync_warnings");
}

/** The notes of the open project, once Rust has walked its folder. No content. */
export function listNotes(): Promise<NotesView> {
  return call("list_notes");
}

/** Opens a note of the open project by its path; Rust checks the path. With `unify`,
 *  a note with mixed line endings is first made uniform (ask the user before). */
export function openNote(path: string, unify = false): Promise<OpenedNote> {
  return call("open_note", { path, unify });
}

/** Hands Rust the editor's text; with `save`, Rust writes it. `revision` is the one
 *  the text is based on: text from before a reload cannot overwrite the file. */
export function updateNote(
  path: string,
  text: string,
  save: boolean,
  revision: number,
): Promise<SaveState> {
  return call("update_note", { path, text, save, revision });
}

/** Waits until something changed outside Liurium, or 30 seconds passed. Returns the
 *  count of changes, nothing else (M3-008). */
export function waitNoteChanges(seen: number): Promise<number> {
  return call("wait_note_changes", { seen });
}

/** Looks at the disk now: the window got focus. */
export function checkNoteChanges(): Promise<void> {
  return call("check_note_changes");
}

/** Looks at the open note's file and brings Rust's state in line with it. */
export function reconcileNote(path: string): Promise<NoteCheck> {
  return call("reconcile_note", { path });
}

/** The user's answer after the note changed outside Liurium. */
export function resolveNoteConflict(
  path: string,
  choice: ConflictChoice,
): Promise<OpenedNote> {
  return call("resolve_note_conflict", { path, choice });
}

/** Leaves the note; refused while its text is not saved, unless the user chose to
 *  drop that text (`discard`). */
export function closeNote(path: string, discard = false): Promise<void> {
  return call("close_note", { path, discard });
}

/** Waits until the window wants to close and a note could not be saved, or 30 seconds
 *  passed (M3-016). */
export function waitCloseQuestion(): Promise<CloseQuestion | null> {
  return call("wait_close_question");
}

/** Answers that question. Without one waiting, it does nothing. */
export function answerCloseQuestion(
  choice: CloseChoice,
): Promise<CloseOutcome> {
  return call("answer_close_question", { choice });
}

/** Opens an address in the browser or mail program; Rust checks it first (M3-012). */
export function openExternalLink(address: string): Promise<void> {
  return call("open_external_link", { address });
}

/** Creates an empty note in a folder ("" for the top). Returns its path. */
export function createNote(folder: string, name: string): Promise<string> {
  return call("create_note", { folder, name });
}

/** Creates a folder inside another ("" for the top). Returns its path. */
export function createFolder(parent: string, name: string): Promise<string> {
  return call("create_folder", { parent, name });
}

/** Renames a note or folder in place. Returns its new path. */
export function renameEntry(path: string, name: string): Promise<string> {
  return call("rename_entry", { path, name });
}

/** Moves a note or folder into a folder ("" for the top). Returns its new path. */
export function moveEntry(path: string, folder: string): Promise<string> {
  return call("move_entry", { path, folder });
}

/** Moves a note or folder into the project's trash (.liurium/trash), which the Notes
 *  page lists (M5-018). */
export function trashEntry(path: string): Promise<void> {
  return call("trash_entry", { path });
}

/** The notes' trash, newest first (M5-018). */
export function notesTrash(): Promise<NotesTrash> {
  return call("notes_trash");
}

/** Puts an item of the trash back at its old place, or under `name` in the same
 *  folder. A taken place is never replaced: the outcome proposes a free name. */
export function restoreTrashedNote(
  id: string,
  name: string | null = null,
): Promise<RestoreOutcome> {
  return call("restore_trashed_note", { id, name });
}

/** Gone for good; only an item in the trash. */
export function deleteTrashedNote(id: string): Promise<void> {
  return call("delete_trashed_note", { id });
}

/** Deletes everything in the notes' trash for good; what cannot go is counted. */
export function emptyNotesTrash(): Promise<EmptiedTrash> {
  return call("empty_notes_trash");
}

/** Every link and tag in the editor's text, with its place (and where a link
 *  leads). Rust only parses the text; nothing is written. */
export function noteLinks(path: string, text: string): Promise<NoteMarks> {
  return call("note_links", { path, text });
}

/** The notes that link to this one, with the line around each link. */
export function backlinksOf(path: string): Promise<BacklinkSource[]> {
  return call("backlinks", { path });
}

/** The open project's notes that hold every word, best first, and every project
 *  whose name does (M4-001). The query is only ever text in Rust. */
export function searchNotes(query: string): Promise<SearchResults> {
  return call("search_notes", { query });
}

/** The open project's columns with their live tasks, in order (M4-003). */
export function taskBoard(): Promise<Board> {
  return call("task_board");
}

/** The trash, last trashed first. */
export function trashedTasks(): Promise<Task[]> {
  return call("trashed_tasks");
}

/** One task with its description. */
export function taskDetail(task: string): Promise<TaskDetail> {
  return call("task_detail", { task });
}

/** The ids of the tasks on the board whose description holds `text`, in any case. */
export function tasksWithDescription(text: string): Promise<string[]> {
  return call("tasks_with_description", { text });
}

/** Writes the board as a Markdown file in the project; `replace` is the owner's word. */
export function exportTasks(replace: boolean): Promise<TaskExport> {
  return call("export_tasks", { replace });
}

/** The same at a place picked in the Windows save dialog, which Rust opens. */
export function exportTasksElsewhere(): Promise<TaskExport> {
  return call("export_tasks_elsewhere");
}

/** A new task at the bottom of `column`. */
export function createTask(column: string, fields: TaskFields): Promise<Board> {
  return call("create_task", { column, fields });
}

/** Replaces a task's fields with these. `seen` is the `updatedMs` they were made from;
 *  a task changed since then is refused as `changed`. */
export function updateTask(
  task: string,
  seen: number,
  fields: TaskFields,
): Promise<Board> {
  return call("update_task", { task, seen, fields });
}

/** To `index` of `column`, counted without the task itself. */
export function moveTask(
  task: string,
  column: string,
  index: number,
): Promise<Board> {
  return call("move_task", { task, column, index });
}

export function trashTask(task: string): Promise<Board> {
  return call("trash_task", { task });
}

export function restoreTask(task: string): Promise<Board> {
  return call("restore_task", { task });
}

/** Gone for good; only a task in the trash. */
export function deleteTask(task: string): Promise<void> {
  return call("delete_task", { task });
}

export function createColumn(name: string): Promise<Board> {
  return call("create_column", { name });
}

export function renameColumn(column: string, name: string): Promise<Board> {
  return call("rename_column", { column, name });
}

export function moveColumn(column: string, index: number): Promise<Board> {
  return call("move_column", { column, index });
}

/** Only an empty column, and never the last one. */
export function deleteColumn(column: string): Promise<Board> {
  return call("delete_column", { column });
}

/** The note's text after one property edit. Rust only changes the text; it saves
 *  through the editor, like typing. */
export function editProperty(
  text: string,
  edit: PropertyEdit,
): Promise<string> {
  return call("edit_property", { text, edit });
}

/** The kinds chosen for property names in the open project. */
export function propertyKinds(): Promise<PropertyKindChoice[]> {
  return call("property_kinds");
}

/** Chooses a kind for a property name; `null` follows the value again. */
export function setPropertyKind(
  name: string,
  kind: PropertyKind | null,
): Promise<void> {
  return call("set_property_kind", { name, kind });
}

/** Every tag of the open project with the notes that carry it. */
export function projectTags(): Promise<TagNotes[]> {
  return call("project_tags");
}

/** The open project's notes, missing notes, tags and linked tasks as a graph. */
export function noteGraph(): Promise<NoteGraph> {
  return call("note_graph");
}

/** Which coding agents could start now, and what is missing for the others. */
export function agentAvailability(): Promise<AgentStatus[]> {
  return call("agent_availability");
}

/** The program a session would start. Looking it up starts nothing. */
export function agentProgram(): Promise<AgentProgram> {
  return call("agent_program");
}

/** Rust opens the file dialog; the page cannot name a program. `null` when the user
 *  cancels. */
export function chooseAgentProgram(): Promise<AgentProgram | null> {
  return call("choose_agent_program");
}

/** Back to the usual place. */
export function forgetAgentProgram(): Promise<AgentProgram> {
  return call("forget_agent_program");
}

/** What sessions in the open project do not get to see. */
export function blockedPaths(project: string): Promise<BlockedPaths> {
  return call("blocked_paths", { project });
}

/** Blocks a file or folder below the project for sessions as well. */
export function blockPath(
  project: string,
  path: string,
): Promise<BlockedPaths> {
  return call("block_path", { project, path });
}

/** Takes back one of the user's own entries. */
export function unblockPath(
  project: string,
  path: string,
): Promise<BlockedPaths> {
  return call("unblock_path", { project, path });
}

/** Starts an agent's session with `prompt` as its first message (M5-007), at a level
 *  (M5-019). Only on the user's click: the text goes to the agent's provider. */
export function startSession(
  project: string,
  prompt: string,
  level: SessionLevel,
): Promise<SessionStart> {
  return call("start_session", { project, prompt, level });
}

/** The sessions of the open project since Liurium started. */
export function sessionList(project: string): Promise<SessionList> {
  return call("session_list", { project });
}

/** Answers with the next revision once any session changed, or after 30 seconds. */
export function waitSessions(seen: number): Promise<number> {
  return call("wait_sessions", { seen });
}

/** A session and what happened in it after `seen`. Its text is untrusted. */
export function sessionView(id: number, seen: number): Promise<SessionView> {
  return call("session_view", { id, seen });
}

/** The user's next message; refused while the agent still answers. */
export function sayToSession(id: number, text: string): Promise<void> {
  return call("say_to_session", { id, text });
}

/** The user's answer to an open question of a session (M5-019). Only on the user's own
 *  click or key, never from text an agent wrote. */
export function answerSession(
  id: number,
  question: number,
  answer: SessionAnswer,
): Promise<void> {
  return call("answer_session", { id, question, answer });
}

/** Takes rights away from a running session; it never gets more. */
export function lowerSession(id: number, level: SessionLevel): Promise<void> {
  return call("lower_session", { id, level });
}

/** Brings back what a file said before the session first changed it; what it says now
 *  goes to the project's trash. Answers with the file's path. */
export function restoreSessionFile(id: number, key: string): Promise<string> {
  return call("restore_session_file", { id, key });
}

/** Ends a session at once, with everything it started. */
export function stopSession(id: number): Promise<void> {
  return call("stop_session", { id });
}

/** Ends all of them and waits until nothing runs any more. Ask the user first. */
export function stopSessions(): Promise<void> {
  return call("stop_sessions");
}

/** The switch for outside agents and who is connected, for the open project. */
export function meetingView(): Promise<MeetingView> {
  return call("meeting_view");
}

/** Answers with the next revision once something changed, or after 30 seconds. */
export function waitMeeting(seen: number): Promise<number> {
  return call("wait_meeting", { seen });
}

/** `project` is the one the page shows; refused if another one is open by now. */
export function allowAgents(project: string, allowed: boolean): Promise<void> {
  return call("allow_agents", { project, allowed });
}

/** Whether a mention in the chat wakes an agent (M5-020); `project` as for
 *  `allowAgents`. */
export function allowWaking(project: string, allowed: boolean): Promise<void> {
  return call("allow_waking", { project, allowed });
}

/** The chat for everyone or, with `task`, that task's thread: the newest posts or those
 *  before `before`. */
export function chatRoom(
  project: string,
  task: string | null,
  before: number | null,
): Promise<ChatRoom> {
  return call("chat_room", { project, task, before });
}

/** Writes a post as the user. */
export function chatWrite(
  project: string,
  text: string,
  task: string | null,
): Promise<Post> {
  return call("chat_write", { project, text, task });
}

/** Gives a note the text from before an agent's change and answers with its path. The
 *  text it has now goes to the project's trash. */
export function restoreNote(project: string, change: number): Promise<string> {
  return call("restore_note", { project, change });
}

/** Answers with the next number once an agent changed tasks or columns, or after 30
 *  seconds. */
export function waitAgentTasks(seen: number): Promise<number> {
  return call("wait_agent_tasks", { seen });
}

async function call<T>(command: string, args?: InvokeArgs): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (reason) {
    throw toCommandFailure(command, reason);
  }
}
