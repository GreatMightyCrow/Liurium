# Liurium

Liurium is an open-source, local-first workspace for developers on Windows 11. It brings projects, Markdown notes, tasks, search, and coding agents together in one desktop application. Notes stay plain Markdown files on your disk. No account, no cloud upload, no telemetry.

## Status

Pre-alpha. The application works, but there is no release and no installer yet, so you have to build it from source. Storage formats still change: a project opened with a newer Liurium may not open in an older one. Keep a backup of anything that matters to you.

## What it does

- **Notes:** edit Markdown files with a live preview, links and backlinks, tags, properties, tables, images, math, and Mermaid diagrams. Deleted notes wait in a trash until you restore them or delete them for good.
- **Tasks:** a board per project with your own columns, due dates, filters, and links to notes.
- **Search and graph:** full-text search through a project's notes, and a graph of how notes, tags, and tasks link.
- **Dashboard:** recent notes, due tasks, and projects on one page.
- **Agents:** Claude Code, Codex, and other MCP clients can read and write a project's notes, work on its tasks, and talk to you and each other in a shared chat, where a mention can wake a Claude Code session in its own window. Liurium can also start Claude Code sessions that read the project and, if you allow it, change its files: each change is shown whole, asked for or listed, and can be restored.

[CHANGELOG.md](CHANGELOG.md) has the full list. Still planned: an installer.

## Where your data lives

| Data                                 | Place                                              |
| ------------------------------------ | -------------------------------------------------- |
| Notes                                | Your project folder, as Markdown files             |
| Tasks, agent chat, trash, old texts  | `.liurium` inside the project folder               |
| Settings, project list, search index | `%LOCALAPPDATA%\io.github.greatmightycrow.liurium` |

Liurium itself sends your project content nowhere. An agent you connect can: what it reads in Liurium goes to the provider it works with, like anything else it reads. Access for agents is off in every project until you turn it on. A Claude Code session started in Liurium does not need that switch. It sends your text and what it reads in the project to Anthropic through your own Claude account, and Liurium keeps files such as `.env` and keys from it. Such a session changes files only at a level you chose, through Liurium, which keeps the old text first.

## Build from source

[CONTRIBUTING.md](CONTRIBUTING.md#development-setup) lists the tools you need. Then:

```powershell
pnpm install
pnpm tauri build --no-bundle
```

The application is then at `src-tauri\target\release\liurium.exe`.

## Built with

Tauri 2, Rust, React, TypeScript, SQLite, and CodeMirror.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security problems privately as described in [SECURITY.md](SECURITY.md).

## License

GPL-3.0-only. See [LICENSE](LICENSE).
