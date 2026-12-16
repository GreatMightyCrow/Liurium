import { useEffect } from "react";
import { checkNoteChanges, waitNoteChanges } from "../../lib/ipc/commands";
import { useWaitFor } from "../useWaitFor";

// Calls `onChange` whenever notes changed outside Liurium (M3-008). The window getting
// focus makes Rust look too, because Windows' reports can fail on network and USB
// drives (owner decision Q1).
export function useNoteChanges(onChange: () => void): void {
  useWaitFor(waitNoteChanges, onChange);

  useEffect(() => {
    const focused = () => {
      checkNoteChanges().catch(() => {
        // The next focus or report tries again; nothing depends on this one.
      });
    };
    window.addEventListener("focus", focused);
    return () => {
      window.removeEventListener("focus", focused);
    };
  }, []);
}
