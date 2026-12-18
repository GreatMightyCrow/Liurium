import {
  type KeyboardEvent,
  type PointerEvent,
  useEffect,
  useRef,
} from "react";
import { followPointer } from "../app/pointerDrag";
import styles from "./Divider.module.css";

/** How far an arrow key moves the divider, in pixels. */
const STEP = 16;

/** A column whose width the user can change (M5-017); see `useColumn`. */
export interface Column {
  name: string;
  /** The custom property its view reads the width from. The view is the element around
   *  both columns whose `data-columns` holds the column's name; one view can hold
   *  several, separated by spaces. */
  property: string;
  /** In pixels. A view may show less when the window is too narrow for it. */
  width: number;
  /** The user's choice; `null` for the normal width. */
  chosen: number | null;
  least: number;
  most: number;
  /** `null` goes back to the normal width. */
  choose: (width: number | null) => void;
}

interface DividerProps {
  label: string;
  column: Column;
  /** Where the column is: right before or right after the divider. */
  of: "before" | "after";
}

/** The line between two columns. Drag it, or use the arrow keys, Home and End; a double
 *  click goes back to the normal width. */
export function Divider({ label, column, of }: DividerProps) {
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);
  const { name, property, width, chosen, least, most, choose } = column;
  // Towards the other side the column gets wider.
  const wider = of === "before" ? 1 : -1;
  const within = (next: number) =>
    Math.round(Math.min(most, Math.max(least, next)));

  /** What shows, which a narrow window can make less than what was chosen. */
  const shown = (divider: Element) => {
    const beside =
      of === "before"
        ? divider.previousElementSibling
        : divider.nextElementSibling;
    return beside?.getBoundingClientRect().width || width;
  };

  const drag = (event: PointerEvent<HTMLDivElement>) => {
    const divider = event.currentTarget;
    const view = divider.closest<HTMLElement>(`[data-columns~="${name}"]`);
    if (event.button !== 0 || view === null) {
      return;
    }
    // Keeps the pointer's shape, also over an embedded frame.
    divider.setPointerCapture(event.pointerId);
    const from = event.clientX;
    const before = shown(divider);
    let next = before;
    stop.current = followPointer(event, {
      // Past React: the page beside it is not drawn anew at every move.
      move: (x) => {
        next = within(before + (x - from) * wider);
        divider.dataset.dragging = "";
        view.style.setProperty(property, `${String(next)}px`);
      },
      drop: () => {
        choose(next);
      },
      end: () => {
        stop.current = null;
        delete divider.dataset.dragging;
        if (chosen === null) {
          view.style.removeProperty(property);
        } else {
          view.style.setProperty(property, `${String(chosen)}px`);
        }
      },
    });
  };

  const press = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    const now = shown(event.currentTarget);
    const next = {
      ArrowLeft: now - STEP * wider,
      ArrowRight: now + STEP * wider,
      Home: least,
      End: most,
    }[event.key];
    if (next !== undefined) {
      event.preventDefault();
      choose(within(next));
    }
  };

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuemin={least}
      aria-valuemax={most}
      aria-valuenow={width}
      aria-valuetext={`${String(width)} pixels`}
      tabIndex={0}
      className={styles.divider}
      data-of={of}
      onPointerDown={drag}
      onKeyDown={press}
      onDoubleClick={() => {
        choose(null);
      }}
    />
  );
}
