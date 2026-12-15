import { useCallback } from "react";
import { useLocation } from "wouter";
import { flushOpenNote } from "../notes/useOpenNote";
import { requestGraphNode } from "./graphRequest";

/** Goes to the Graph page with the note selected. The open note is saved first,
 *  so links just typed are drawn. */
export function useShowInGraph(): (path: string) => void {
  const [, navigate] = useLocation();
  return useCallback(
    (path: string) => {
      void flushOpenNote()
        .catch(() => {
          // The note shows its own save failure; the graph draws what is saved.
        })
        .then(() => {
          requestGraphNode(`note:${path}`);
          navigate("/graph");
        });
    },
    [navigate],
  );
}
