import { type CSSProperties, useState } from "react";
import type { Column } from "../ui/Divider";

// Layout choices remembered in this window's storage (M3-014, M5-017): whether the app
// sidebar is collapsed, whether the note list shows, how wide the columns are. They are looks for one viewer, not
// project data. Storage can be missing or refuse writes; the default applies then.

function read(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function readBoolean(key: string): boolean | null {
  const value = read(key);
  return value === "true" ? true : value === "false" ? false : null;
}

function write(key: string, value: boolean | number | null): void {
  try {
    if (value === null) {
      window.localStorage.removeItem(key);
    } else {
      window.localStorage.setItem(key, String(value));
    }
  } catch {
    // Not remembered; the choice still holds while the window is open.
  }
}

/** A boolean choice with a default, remembered under `key`. */
export function useLayoutChoice(
  key: string,
  fallback: boolean,
): [boolean, (value: boolean) => void] {
  const [value, setValue] = useState(() => readBoolean(key) ?? fallback);
  return [
    value,
    (next) => {
      write(key, next);
      setValue(next);
    },
  ];
}

const NOTES_KEY = "liurium.sidebar.collapsed.notes";
const OTHER_KEY = "liurium.sidebar.collapsed.other";

/** Whether `location` is on the Notes page, where the sidebar starts collapsed. */
export function onNotes(location: string): boolean {
  return location === "/notes" || location.startsWith("/notes/");
}

/** The app sidebar: collapsed on Notes and open elsewhere unless the user chose
 *  otherwise there (owner, 2026-11-04). */
export function useSidebarCollapsed(
  location: string,
): [boolean, (collapsed: boolean) => void] {
  const [onNotesPage, setOnNotesPage] = useLayoutChoice(NOTES_KEY, true);
  const [elsewhere, setElsewhere] = useLayoutChoice(OTHER_KEY, false);
  return onNotes(location)
    ? [onNotesPage, setOnNotesPage]
    : [elsewhere, setElsewhere];
}

/** Every column that can be dragged, in pixels: its normal width (the token of the same
 *  name, checked in `tokens.test.ts`) and how far it goes. No column can vanish. */
export const columns = {
  sidebar: { normal: 240, least: 180, most: 400 },
  "notes-list": { normal: 280, least: 200, most: 520 },
  "local-graph": { normal: 288, least: 200, most: 640 },
  "task-panel": { normal: 360, least: 280, most: 720 },
  "graph-panel": { normal: 320, least: 240, most: 560 },
  "agents-panel": { normal: 320, least: 240, most: 560 },
  "notes-trash": { normal: 320, least: 240, most: 560 },
} as const;

/** For the element around a column and the page beside it. */
export interface ColumnView {
  "data-columns": string;
  style: CSSProperties | undefined;
}

/** A column's width, the same in all projects, and what to spread on its view. */
export function useColumn(name: keyof typeof columns): [Column, ColumnView] {
  const { normal, least, most } = columns[name];
  const key = `liurium.width.${name}`;
  const property = `--width-${name}`;
  const [chosen, setChosen] = useState(() => {
    const stored = Number.parseInt(read(key) ?? "", 10);
    return Number.isNaN(stored)
      ? null
      : Math.min(most, Math.max(least, stored));
  });
  const column = {
    name,
    property,
    width: chosen ?? normal,
    chosen,
    least,
    most,
    choose: (width: number | null) => {
      write(key, width);
      setChosen(width);
    },
  };
  // React knows custom properties in `style`, its types do not.
  const style =
    chosen === null
      ? undefined
      : ({ [property]: `${String(chosen)}px` } as CSSProperties);
  return [column, { "data-columns": name, style }];
}
