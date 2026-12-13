import { ArrowDown, ArrowUp, CircleX, SlidersHorizontal } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { Button } from "../../ui/Button";
import { Dialog, DialogClose } from "../../ui/Dialog";
import { IconButton } from "../../ui/IconButton";
import { commandErrorMessage } from "../commandErrorMessage";
import styles from "./Dashboard.module.css";
import { type Arranged, arrange, moved } from "./layout";
import type { LayoutState } from "./useLayout";
import type { WidgetDefinition } from "./widget";

interface CustomizeDialogProps {
  widgets: readonly WidgetDefinition[];
  state: LayoutState;
  onChange: (next: Arranged[]) => void;
}

/** After a move, focus goes back to the moved widget's button in its new row, or
 *  to the other arrow when the row reached an end and its own is disabled. */
interface Refocus {
  id: string;
  direction: "up" | "down";
}

// Which widgets show, and in which order (M4-007, owner's choice of a dialog). A
// checkbox per widget, arrows to move it; every change shows at once and is saved.
// The day line and the search field are not widgets and always show.
export function CustomizeDialog({
  widgets,
  state,
  onChange,
}: CustomizeDialogProps) {
  const list = useRef<HTMLOListElement>(null);
  const [refocus, setRefocus] = useState<Refocus | null>(null);

  useLayoutEffect(() => {
    if (refocus === null || list.current === null) {
      return;
    }
    const row = list.current.querySelector(`[data-id="${refocus.id}"]`);
    const same = row?.querySelector<HTMLButtonElement>(
      `[data-move="${refocus.direction}"]`,
    );
    const other = row?.querySelector<HTMLButtonElement>(
      `[data-move="${refocus.direction === "up" ? "down" : "up"}"]`,
    );
    (same?.disabled === false ? same : other)?.focus();
    setRefocus(null);
  }, [refocus]);

  const ready = state.status === "ready";
  const arranged = ready ? state.arranged : [];

  const move = (at: number, direction: "up" | "down") => {
    const to = direction === "up" ? at - 1 : at + 1;
    onChange(moved(arranged, at, to));
    setRefocus({ id: arranged[at].widget.id, direction });
  };

  return (
    <Dialog
      title="Customize dashboard"
      description="Choose which sections show and in which order. The date line and the search field always show."
      trigger={
        <Button variant="ghost" disabled={!ready}>
          <SlidersHorizontal
            className={styles.icon}
            strokeWidth={1.5}
            aria-hidden
          />
          Customize
        </Button>
      }
      actions={
        <>
          <Button
            onClick={() => {
              onChange(arrange(widgets, []));
            }}
          >
            Reset to default
          </Button>
          <DialogClose variant="primary">Done</DialogClose>
        </>
      }
    >
      {ready && state.fellBack && (
        <p className={styles.note}>
          The saved arrangement could not be read, so the default shows. A
          change here replaces it.
        </p>
      )}
      {ready && state.loadError !== null && (
        <p className={styles.note}>
          The saved arrangement could not be loaded, so the default shows.{" "}
          {commandErrorMessage(state.loadError)}
        </p>
      )}
      {ready && state.saveError !== null && (
        <p role="alert" className={styles.note}>
          <CircleX
            className={[styles.icon, styles.danger].join(" ")}
            strokeWidth={1.5}
            aria-hidden
          />
          The change could not be saved and was taken back.{" "}
          {commandErrorMessage(state.saveError)}
        </p>
      )}
      <ol ref={list} className={styles.arrange}>
        {arranged.map(({ widget, shown }, at) => (
          <li key={widget.id} data-id={widget.id} className={styles.place}>
            <label className={styles.show}>
              <input
                type="checkbox"
                checked={shown}
                onChange={(event) => {
                  onChange(
                    arranged.map((each) =>
                      each.widget.id === widget.id
                        ? { ...each, shown: event.target.checked }
                        : each,
                    ),
                  );
                }}
              />
              {widget.title}
            </label>
            <IconButton
              icon={ArrowUp}
              label={`Move ${widget.title} up`}
              size="sm"
              data-move="up"
              disabled={at === 0}
              onClick={() => {
                move(at, "up");
              }}
            />
            <IconButton
              icon={ArrowDown}
              label={`Move ${widget.title} down`}
              size="sm"
              data-move="down"
              disabled={at === arranged.length - 1}
              onClick={() => {
                move(at, "down");
              }}
            />
          </li>
        ))}
      </ol>
    </Dialog>
  );
}
