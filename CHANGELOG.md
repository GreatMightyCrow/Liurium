# Changelog

All notable changes to this project are documented in this file. The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

Nothing has been released yet. This section lists what the application can do today when built from source.

### Added

#### Projects

- Add an existing folder as a project. Adding it writes only a `.liurium` folder into it.
- Project list grouped by when a project was last opened; projects can be renamed, removed from the list without touching the folder, and located again after the folder was moved.
- A copied project folder can be made a separate project.
- One-time warning for projects inside a OneDrive or Dropbox folder.

#### Notes

- Notes are plain `.md` and `.markdown` files in the project folder, found in the background and shown in a folder tree.
- Editor with automatic saving. A note that changed on disk is never overwritten silently: Liurium asks whether to keep both versions, keep yours, or load the one on disk.
- Live preview that shows formatted text and brings the Markdown marks back at the cursor, and a source view.
- Create, rename, move, and delete notes and folders, also by dragging. Deleted items go to a trash inside the project.
- Trash on the Notes page: see what was deleted, from where and when, restore it to its old place, delete single items for good, or empty the trash. Both ask first. A taken place is never replaced; Liurium proposes another name. Links in the trash are never followed, and items holding a write-protected file are kept.
- Wikilinks and Markdown links between notes, with suggestions after `[[`, a question for ambiguous links, and an offer to create missing notes.
- Backlinks with the line around each link.
- Tags and aliases from text and front matter, and a tab to browse notes by tag.
- Front matter as an editable properties box.
- Tables edited in their cells, and foldable callouts.
- Local images including SVG, math formulas (KaTeX), and Mermaid diagrams. Remote images are never requested.
- Web and mail links open in the browser or mail program. A link whose text shows a different address asks first.
- Changes made by other programs show up by themselves.

#### Search

- Full-text search through the open project's notes, with the matching line shown. It finds parts of words and ignores case and accents. `Ctrl + Shift + F` opens it from anywhere.

#### Tasks

- Board per project with own columns, priority, due date, tags, and links to notes.
- Cards move by dragging or with the keyboard. Deleted tasks go to a trash and can be restored.
- Filters by text, tag, priority, and due date.
- Export of all tasks to one Markdown file.

#### Dashboard

- Start page with recently edited notes, due tasks, the board at a glance, and recent projects. Widgets can be hidden and reordered.

#### Graph

- Graph of a project's notes, tags, and tasks, with filters by text, folder, tag, and distance.
- Local graph beside a note.

#### Agents

- Claude Code, Codex, and other MCP clients can connect to the open project. The switch is set per project and off by default.
- Through Liurium, connected agents can read, add, change, move, and trash notes and tasks. Liurium gives them no way to delete either for good, or to overwrite a note or task that changed since they read it. A note you are still writing in is left alone. This also applies to projects whose agent switch is already on.
- Liurium copies the project's database before a connection's first change, and keeps a note's old text before each change to it. "Restore" in the chat brings that text back. Old texts take at most 200 MB per project; the oldest go first.
- Chat shared by you and all connected agents, with a thread per task, and an overview of who is connected and what they work on.
- Claude Code sessions inside Liurium, started on the Agents page or with "Start agent…" at a task. They use your own Claude Code installation and account. The dialog shows the whole text before it is sent. Folder, state, time, and Stop stay in sight, and up to three sessions run at once.
- A session reads, lists, and searches files only through Liurium, which shows each look and refuses `.env` files, keys, `.git`, `.liurium`, and the paths you add in Settings. It goes by names: a secret in an ordinary file is not recognized.
- Closing the window, changing the project, or restarting asks before open sessions are stopped. Nothing of a session is kept after Liurium closes.
- A session can also change files: you choose Read only, Edit with approval, or Edit freely when you start it. Only one session at a time may change files, and a running session's level can only go down.
- At Edit with approval, a session asks before each change and shows all of it, the old text beside the new one. "No" has the focus, so Enter alone says no, and Allow works only after a short moment. Edit freely writes without asking, except for files that run or configure programs by themselves, such as `package.json`, `CLAUDE.md` or `.github`, which always ask. A question nobody answers for 15 minutes counts as no.
- Characters that are invisible or turn the reading direction are shown by their code in a question, so a change cannot look like something else.
- Before a session first changes a file, Liurium keeps its old text in the project. "Changed by this session" lists every file with Restore, which brings the old text back and moves the current one to the project's trash. Liurium writes nothing it cannot restore without saying so in the question, and never writes a file that has unsaved text in the editor or changed after you were asked.
- A session that waits for your answer is marked in the session list and with a dot at Agents in the sidebar.
- Write `@` and an agent's name in the chat or a thread to mention it; the field suggests the names, and an agent learns which posts mention it.
- With "Mentions wake agents" switched on (per project, off by default), a mention wakes a Claude Code session outside Liurium in its own window, if Liurium's wake hook is added to Claude Code (shown under Connect an agent). The hook waits without costing anything, and tells the agent only that it was mentioned. Agents can wake each other at most 6 times in 10 minutes per project; your mentions always wake. Codex is not woken this way, because its hook would hold your own messages while it waits.

#### Application

- Four themes, orange or mint with a tinted or a graphite base, each in dark and light. The mode can follow Windows.
- Three window frames: Liurium's own title bar, the Windows title bar, or none.
- Sidebar that collapses to its icons, and dividers between columns that can be dragged or moved with the keyboard.
- Zoom from 50 to 200 %, keyboard operation, and support for Windows contrast themes.
- Settings for appearance, startup, zoom, and application data.
- Bundled fonts Atkinson Hyperlegible Next (interface) and Atkinson Hyperlegible Mono (code).
- Only one Liurium runs per user; a second start brings the running window to the front.

### Security

- Strict Content Security Policy and a reviewed permission for every command the page may call.
- File access stays inside the opened project. Links and junctions that lead outside are refused.
- Files are written atomically, and databases are copied before they are upgraded.
- Diagrams run in a sandboxed frame without access to the application.
