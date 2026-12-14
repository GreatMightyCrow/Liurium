import { Waypoints, X } from "lucide-react";
import { useEffect, useId, useMemo, useState } from "react";
import { useLocation } from "wouter";
import { type NoteGraph, noteGraph } from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { IconButton } from "../../ui/IconButton";
import { GraphCanvas } from "../graph/GraphCanvas";
import { neighbourhood, type ViewNode, viewGraph } from "../graph/model";
import { kindNames } from "../graph/KindMark";
import { requestGraphNode } from "../graph/graphRequest";
import { useGraphLayout } from "../graph/useGraphLayout";
import { useLayoutChoice } from "../layoutChoice";
import styles from "./LocalGraph.module.css";

type Loaded =
  | { status: "loading" }
  | { status: "failed" }
  | { status: "ready"; graph: NoteGraph };

interface LocalGraphProps {
  /** The open note. */
  path: string;
  /** Changes when notes changed outside Liurium, so the graph is asked for again. */
  refresh?: number;
  onOpen: (path: string) => void;
  onHide: () => void;
}

// The open note and the nodes linked to it, in a column beside the note (M5-002,
// owner decision Q2: L2). Filtered from the project's graph; asked for again when
// another note opens, so links saved in the note before show.
export function LocalGraph({
  path,
  refresh = 0,
  onOpen,
  onHide,
}: LocalGraphProps) {
  const [loaded, setLoaded] = useState<Loaded>({ status: "loading" });
  const [deeper, setDeeper] = useLayoutChoice(
    "liurium.notes.localGraphDeeper",
    false,
  );
  const [selected, setSelected] = useState<number | null>(0);
  const [, navigate] = useLocation();
  const hintId = useId();

  useEffect(() => {
    let current = true;
    noteGraph().then(
      (graph) => {
        if (current) setLoaded({ status: "ready", graph });
      },
      () => {
        if (current) setLoaded({ status: "failed" });
      },
    );
    return () => {
      current = false;
    };
  }, [path, refresh]);

  const key = `note:${path}`;
  const local = useMemo(
    () =>
      loaded.status === "ready"
        ? neighbourhood(viewGraph(loaded.graph), key, deeper ? 2 : 1)
        : null,
    [loaded, key, deeper],
  );
  const placed = useGraphLayout(local, 0);
  const [shownFor, setShownFor] = useState(local);
  if (shownFor !== local) {
    // Another note or depth: the open note is selected again.
    setShownFor(local);
    setSelected(0);
  }

  let body;
  if (loaded.status === "loading") {
    body = null;
  } else if (loaded.status === "failed") {
    body = <p className={styles.quiet}>The graph could not be loaded.</p>;
  } else if (local === null) {
    body = (
      <p className={styles.quiet}>
        This note is not in the graph. A note shows once it is saved, and a very
        large project keeps only its most linked notes.
      </p>
    );
  } else if (placed.status === "failed") {
    body = <p className={styles.quiet}>The graph could not be arranged.</p>;
  } else if (placed.status === "arranging") {
    body = <div className={styles.drawing} />;
  } else {
    const linked = placed.graph.nodes.length - 1;
    body = (
      <>
        <div className={styles.drawing}>
          <GraphCanvas
            graph={placed.graph}
            positions={placed.positions}
            selected={selected}
            onSelect={setSelected}
            onOpen={(index) => {
              const target = placed.graph.nodes[index].path;
              if (target !== null && target !== path) onOpen(target);
            }}
            clickOpens
            surface="surface"
            compact
            label={`Local graph of ${placed.graph.nodes[0].label}`}
            describedBy={hintId}
          />
        </div>
        <p id={hintId} className={styles.quiet}>
          {linked === 0
            ? "Nothing links here yet."
            : `${String(linked)} linked. Click or press Enter to open a note.`}
        </p>
        <p className={styles.hidden} role="status">
          {selected === null ? "" : selectedText(placed.graph.nodes[selected])}
        </p>
      </>
    );
  }

  return (
    <aside className={styles.column} aria-label="Local graph">
      <div className={styles.top}>
        <h3 className={styles.title}>Local graph</h3>
        <IconButton
          label="Show in Graph"
          icon={Waypoints}
          size="sm"
          onClick={() => {
            requestGraphNode(key);
            navigate("/graph");
          }}
        />
        <IconButton
          label="Close local graph"
          icon={X}
          size="sm"
          onClick={onHide}
        />
      </div>
      <div className={styles.depth} role="group" aria-label="Depth">
        <Button
          size="sm"
          className={styles.choice}
          aria-pressed={!deeper}
          onClick={() => {
            setDeeper(false);
          }}
        >
          Direct links
        </Button>
        <Button
          size="sm"
          className={styles.choice}
          aria-pressed={deeper}
          onClick={() => {
            setDeeper(true);
          }}
        >
          Two steps
        </Button>
      </div>
      {body}
    </aside>
  );
}

/** What a screen reader hears when a node is selected. */
function selectedText(node: ViewNode): string {
  return node.kind === "note"
    ? node.label
    : `${node.label}, ${kindNames[node.kind].toLowerCase()}`;
}
