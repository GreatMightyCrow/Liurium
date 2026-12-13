import { useCallback, useEffect, useRef, useState } from "react";
import {
  getDashboardLayout,
  setDashboardLayout,
  type WidgetPlace,
} from "../../lib/ipc/commands";
import { type CommandError, CommandFailure } from "../../lib/ipc/errors";
import { type Arranged, arrange, toStored } from "./layout";
import type { WidgetDefinition } from "./widget";

function errorOf(reason: unknown): CommandError {
  return reason instanceof CommandFailure ? reason.error : { kind: "internal" };
}

export type LayoutState =
  | { status: "loading" }
  | {
      status: "ready";
      arranged: Arranged[];
      /** A stored arrangement could not be read; the default shows. */
      fellBack: boolean;
      /** Loading failed; the default shows. */
      loadError: CommandError | null;
      /** The last change could not be saved and was taken back. */
      saveError: CommandError | null;
    };

// The dashboard's arrangement (M4-007): loaded once, changed by the Customize dialog.
// A change shows at once and is saved; saves run one after another, and one that
// fails puts back what was saved last and says why.
export function useLayout(widgets: readonly WidgetDefinition[]): {
  state: LayoutState;
  change: (next: Arranged[]) => void;
} {
  const [stored, setStored] = useState<WidgetPlace[] | null>(null);
  const [fellBack, setFellBack] = useState(false);
  const [loadError, setLoadError] = useState<CommandError | null>(null);
  const [saveError, setSaveError] = useState<CommandError | null>(null);
  /** What Rust holds, as far as the page knows. */
  const saved = useRef<WidgetPlace[]>([]);
  /** The arrangement shown, also before its save ends. */
  const latest = useRef<WidgetPlace[]>([]);
  const queue = useRef<Promise<void>>(Promise.resolve());

  useEffect(() => {
    let current = true;
    getDashboardLayout().then(
      (view) => {
        if (current) {
          saved.current = view.layout.widgets;
          latest.current = view.layout.widgets;
          setStored(view.layout.widgets);
          setFellBack(view.fellBack);
        }
      },
      (reason: unknown) => {
        if (current) {
          setStored([]);
          setLoadError(errorOf(reason));
        }
      },
    );
    return () => {
      current = false;
    };
  }, []);

  const change = useCallback((next: Arranged[]) => {
    const places = toStored(next, latest.current);
    latest.current = places;
    setStored(places);
    setSaveError(null);
    queue.current = queue.current.then(() =>
      setDashboardLayout({ widgets: places }).then(
        () => {
          saved.current = places;
          setFellBack(false);
        },
        (reason: unknown) => {
          // A later change, still to be saved, holds this one too; only the last
          // change puts back what was saved.
          if (latest.current === places) {
            latest.current = saved.current;
            setStored(saved.current);
          }
          setSaveError(errorOf(reason));
        },
      ),
    );
  }, []);

  if (stored === null) {
    return { state: { status: "loading" }, change };
  }
  return {
    state: {
      status: "ready",
      arranged: arrange(widgets, stored),
      fellBack,
      loadError,
      saveError,
    },
    change,
  };
}
