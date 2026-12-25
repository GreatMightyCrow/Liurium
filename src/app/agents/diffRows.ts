import type { SessionHunk, SessionLine } from "../../lib/ipc/commands";

type SessionLineKind = SessionLine["kind"];

/** One side of a row: a line with its number in that version of the file. */
export interface DiffCell {
  number: number;
  text: string;
  kind: SessionLineKind;
}

/** A row of the side-by-side view (M5-019, look C): the old line on the left, the new
 *  one on the right; a side without a line is `null`. */
export interface DiffRow {
  old: DiffCell | null;
  new: DiffCell | null;
}

/** Removed and added lines that stand together are paired row by row, so a changed line
 *  stands beside what replaces it. */
export function diffRows({
  oldStart,
  newStart,
  lines,
}: SessionHunk): DiffRow[] {
  const rows: DiffRow[] = [];
  let oldNumber = oldStart;
  let newNumber = newStart;
  let removed: DiffCell[] = [];
  let added: DiffCell[] = [];
  const pair = () => {
    for (
      let index = 0;
      index < Math.max(removed.length, added.length);
      index++
    ) {
      rows.push({
        old: index < removed.length ? removed[index] : null,
        new: index < added.length ? added[index] : null,
      });
    }
    removed = [];
    added = [];
  };
  for (const { kind, text } of lines) {
    switch (kind) {
      case "removed":
        removed.push({ number: oldNumber++, text, kind });
        break;
      case "added":
        added.push({ number: newNumber++, text, kind });
        break;
      case "same":
        pair();
        rows.push({
          old: { number: oldNumber++, text, kind },
          new: { number: newNumber++, text, kind },
        });
        break;
    }
  }
  pair();
  return rows;
}

export interface ChangeSize {
  places: number;
  added: number;
  removed: number;
}

export function changeSize(hunks: readonly SessionHunk[]): ChangeSize {
  let added = 0;
  let removed = 0;
  for (const { lines } of hunks) {
    for (const { kind } of lines) {
      if (kind === "added") {
        added++;
      } else if (kind === "removed") {
        removed++;
      }
    }
  }
  return { places: hunks.length, added, removed };
}

const count = (number: number, one: string, many: string) =>
  `${String(number)} ${number === 1 ? one : many}`;

/** "2 places: 3 lines added, 1 removed", or "new file, 6 lines". */
export function sizeWords(size: ChangeSize, created: boolean): string {
  if (created) {
    if (size.added === 0) {
      return "new empty file";
    }
    return `new file, ${count(size.added, "line", "lines")}`;
  }
  const parts = [
    size.added > 0 ? `${count(size.added, "line", "lines")} added` : null,
    size.removed > 0
      ? size.added > 0
        ? `${String(size.removed)} removed`
        : `${count(size.removed, "line", "lines")} removed`
      : null,
  ].filter((part) => part !== null);
  const where = count(size.places, "place", "places");
  return parts.length === 0 ? where : `${where}: ${parts.join(", ")}`;
}
