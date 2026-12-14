import type { NodeKind } from "./model";
import styles from "./KindMark.module.css";

/** Display names of the kinds, for the legend and the panel. */
export const kindNames: Record<NodeKind, string> = {
  note: "Note",
  missing: "Missing note",
  tag: "Tag",
  task: "Task",
};

/** The kind's shape as drawn in the graph, small, beside text that names it. */
export function KindMark({ kind }: { kind: NodeKind }) {
  return (
    <svg className={styles.mark} viewBox="0 0 12 12" aria-hidden="true">
      {kind === "note" && (
        <circle cx="6" cy="6" r="4" className={styles.filled} />
      )}
      {kind === "missing" && (
        <circle cx="6" cy="6" r="4" className={styles.dashed} />
      )}
      {kind === "tag" && (
        <path d="M6 1.5 10.5 6 6 10.5 1.5 6Z" className={styles.line} />
      )}
      {kind === "task" && (
        <rect
          x="2"
          y="2"
          width="8"
          height="8"
          rx="1.5"
          className={styles.line}
        />
      )}
    </svg>
  );
}
