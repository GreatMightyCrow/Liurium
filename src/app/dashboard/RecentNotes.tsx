import { FileText } from "lucide-react";
import { Link } from "wouter";
import { listNotes, type NoteEntry } from "../../lib/ipc/commands";
import { noteHref } from "../NotesPage";
import { nameOf, parentOf } from "../notes/tree";
import styles from "./Dashboard.module.css";
import { NoProject, useWidgetData, WidgetContent } from "./widget";

/** The widget shows at most this many notes, one row of tiles at the window's start size. */
export const RECENT_NOTES = 5;

/** The most recently changed notes first; the same time keeps path order. */
export function recentNotes(
  notes: readonly NoteEntry[],
  count = RECENT_NOTES,
): NoteEntry[] {
  return [...notes]
    .sort((a, b) => b.modifiedMs - a.modifiedMs || a.path.localeCompare(b.path))
    .slice(0, count);
}

const changedAt = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

// The open project's notes that changed last, each a tile that opens the note.
// Times come from the files, so changes made outside Liurium count too.
export function RecentNotes() {
  const { data, reload } = useWidgetData(listNotes);
  return (
    <WidgetContent
      data={data}
      loading="Loading notes…"
      failed="Notes could not be listed."
      onRetry={reload}
    >
      {(view) => {
        if (view.state === "noProject") {
          return (
            <NoProject text="No project is open. Open one to see its notes here." />
          );
        }
        if (view.notes.length === 0) {
          return <p className={styles.note}>This project has no notes yet.</p>;
        }
        return (
          <ol className={styles.tiles}>
            {recentNotes(view.notes).map((note) => {
              const folder = parentOf(note.path);
              const changed = new Date(note.modifiedMs);
              return (
                <li key={note.path}>
                  <Link href={noteHref(note.path)} className={styles.tile}>
                    <FileText
                      className={styles.icon}
                      strokeWidth={1.5}
                      aria-hidden
                    />
                    <span className={styles.tileName}>{nameOf(note.path)}</span>
                    <span className={styles.meta}>
                      {folder !== "" && <>{folder} · </>}
                      <time dateTime={changed.toISOString()}>
                        {changedAt.format(changed)}
                      </time>
                    </span>
                  </Link>
                </li>
              );
            })}
          </ol>
        );
      }}
    </WidgetContent>
  );
}
