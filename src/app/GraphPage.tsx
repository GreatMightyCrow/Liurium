import { Maximize, Minus, PanelRightOpen, Plus, Waypoints } from "lucide-react";
import {
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from "react";
import { useLocation } from "wouter";
import {
  getCurrentProject,
  type NoteGraph,
  noteGraph,
} from "../lib/ipc/commands";
import { type CommandError, CommandFailure } from "../lib/ipc/errors";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";
import { PageHeader } from "../ui/PageHeader";
import { EmptyState, ErrorState, LoadingState } from "../ui/StateView";
import { commandErrorMessage } from "./commandErrorMessage";
import { GraphCanvas, type GraphCanvasHandle } from "./graph/GraphCanvas";
import { takeGraphRequest } from "./graph/graphRequest";
import { GraphPanel } from "./graph/GraphPanel";
import { KindMark, kindNames } from "./graph/KindMark";
import {
  countKinds,
  linksOf,
  type NodeKind,
  type Shown,
  type ViewGraph,
  viewGraph,
} from "./graph/model";
import { useGraphLayout } from "./graph/useGraphLayout";
import { useLayoutChoice } from "./layoutChoice";
import { noteHref } from "./NotesPage";
import { useNoteChanges } from "./notes/useNoteChanges";
import styles from "./GraphPage.module.css";

type Loaded =
  | { status: "loading" }
  | { status: "noProject" }
  | { status: "failed"; error: CommandError }
  | { status: "ready"; graph: NoteGraph };

function errorOf(reason: unknown): CommandError {
  return reason instanceof CommandFailure ? reason.error : { kind: "internal" };
}

async function loadGraph(): Promise<Loaded> {
  try {
    const current = await getCurrentProject();
    if (current.state === "none") {
      return { status: "noProject" };
    }
    if (current.state === "unavailable") {
      return { status: "failed", error: current.error };
    }
    return { status: "ready", graph: await noteGraph() };
  } catch (reason: unknown) {
    return { status: "failed", error: errorOf(reason) };
  }
}

/** The kinds shown besides notes, kept while the window is open. */
let chosenShown: Shown = { missing: true, tag: true, task: true };

const toggles: { kind: Exclude<NodeKind, "note">; label: string }[] = [
  { kind: "missing", label: "Missing notes" },
  { kind: "tag", label: "Tags" },
  { kind: "task", label: "Tasks" },
];

const count = (value: number, one: string, many: string) =>
  `${value.toLocaleString("en")} ${value === 1 ? one : many}`;

// The open project's notes and how they link (M5-002), drawn from the graph Rust
// builds (M5-001). A side panel lists the selected node's links and can be hidden.
export function GraphPage() {
  const [loaded, setLoaded] = useState<Loaded>({ status: "loading" });
  const [version, setVersion] = useState(0);
  const [shown, setShown] = useState<Shown>(chosenShown);
  const [panelHidden, setPanelHidden] = useLayoutChoice(
    "liurium.graph.panelHidden",
    false,
  );
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const canvas = useRef<GraphCanvasHandle>(null);
  const hintId = useId();
  const [, navigate] = useLocation();

  useEffect(() => {
    let current = true;
    void loadGraph().then((next) => {
      if (!current) return;
      setLoaded(next);
      // A note chosen in the local graph beside a note is selected here.
      const wanted = takeGraphRequest();
      if (wanted !== null) setSelectedKey(wanted);
    });
    return () => {
      current = false;
    };
  }, [version]);
  useNoteChanges(() => {
    setVersion((last) => last + 1);
  });

  const view = useMemo(
    () => (loaded.status === "ready" ? viewGraph(loaded.graph, shown) : null),
    [loaded, shown],
  );
  const placed = useGraphLayout(view);
  const drawn: ViewGraph | null =
    placed.status === "ready" ? placed.graph : null;
  const selected = useMemo(() => {
    if (drawn === null || selectedKey === null) return null;
    const index = drawn.nodes.findIndex((node) => node.key === selectedKey);
    return index < 0 ? null : index;
  }, [drawn, selectedKey]);

  const select = useCallback(
    (index: number | null) => {
      setSelectedKey(
        index === null || drawn === null ? null : drawn.nodes[index].key,
      );
    },
    [drawn],
  );
  const open = useCallback(
    (index: number) => {
      const path = drawn?.nodes[index].path ?? null;
      if (path !== null) navigate(noteHref(path));
    },
    [drawn, navigate],
  );

  if (loaded.status === "loading") {
    return (
      <Page>
        <LoadingState label="Loading the graph…" />
      </Page>
    );
  }
  if (loaded.status === "noProject") {
    return (
      <Page>
        <EmptyState
          icon={Waypoints}
          title="No project is open"
          description="The graph shows how a project's notes link. Open a project to see it."
          action={
            <Button
              onClick={() => {
                navigate("/projects");
              }}
            >
              Go to Projects
            </Button>
          }
        />
      </Page>
    );
  }
  if (loaded.status === "failed") {
    return (
      <Page>
        <ErrorState
          title="The graph could not be loaded"
          description={commandErrorMessage(loaded.error)}
        />
      </Page>
    );
  }

  const { graph } = loaded;
  const kinds = countKinds(graph);
  const notices: string[] = [];
  if (graph.truncated) {
    notices.push(
      `This project is large, so the graph shows the ${count(graph.nodes.length, "node", "nodes")} with the most links.`,
    );
  }
  if (graph.tasksUnreadable) {
    notices.push("The tasks could not be read, so the graph shows none.");
  }
  if (graph.ambiguousLinks > 0) {
    notices.push(
      `${count(graph.ambiguousLinks, "link fits", "links fit")} more than one note and ${graph.ambiguousLinks === 1 ? "is" : "are"} not drawn.`,
    );
  }

  const actions = (
    <>
      <p className={styles.counts}>
        {`${count(kinds.note, "note", "notes")} · ${count(graph.edges.length, "link", "links")}`}
      </p>
      <div
        className={styles.toggles}
        role="group"
        aria-label="Show in the graph"
      >
        {toggles.map(({ kind, label }) => (
          <Button
            key={kind}
            size="sm"
            className={styles.toggle}
            aria-pressed={shown[kind]}
            onClick={() => {
              const next = { ...shown, [kind]: !shown[kind] };
              chosenShown = next;
              setShown(next);
            }}
          >
            <KindMark kind={kind} />
            {label}
          </Button>
        ))}
      </div>
      {panelHidden && (
        <IconButton
          label="Show panel"
          icon={PanelRightOpen}
          size="sm"
          onClick={() => {
            setPanelHidden(false);
          }}
        />
      )}
    </>
  );

  const announcement =
    drawn === null || selected === null ? "" : describe(drawn, selected);

  return (
    <Page actions={actions}>
      {notices.length > 0 && (
        <div className={styles.notices}>
          {notices.map((notice) => (
            <p key={notice} className={styles.notice}>
              {notice}
            </p>
          ))}
        </div>
      )}
      <div className={styles.work}>
        <div className={styles.stage}>
          {placed.status === "arranging" && (
            <LoadingState
              label={`Arranging ${count(view?.nodes.length ?? 0, "node", "nodes")}…`}
            />
          )}
          {placed.status === "failed" && (
            <ErrorState
              title="The graph could not be arranged"
              description="Try again by opening the page again."
            />
          )}
          {placed.status === "ready" && placed.graph.nodes.length === 0 && (
            <EmptyState
              icon={Waypoints}
              title="Nothing to draw yet"
              description="Notes appear here once the project has some."
            />
          )}
          {placed.status === "ready" && placed.graph.nodes.length > 0 && (
            <>
              <GraphCanvas
                handle={canvas}
                graph={placed.graph}
                positions={placed.positions}
                selected={selected}
                onSelect={select}
                onOpen={open}
                label={`Graph of ${count(kinds.note, "note", "notes")}`}
                describedBy={hintId}
              />
              <p id={hintId} className={styles.hint}>
                Click a node to select it, double-click or Enter to open a note.
                Arrow keys move between linked nodes; plus, minus and 0 zoom.
              </p>
              <div className={styles.zoom}>
                <IconButton
                  label="Zoom in"
                  icon={Plus}
                  variant="secondary"
                  size="sm"
                  onClick={() => canvas.current?.zoomBy(1.25)}
                />
                <IconButton
                  label="Zoom out"
                  icon={Minus}
                  variant="secondary"
                  size="sm"
                  onClick={() => canvas.current?.zoomBy(0.8)}
                />
                <IconButton
                  label="Show the whole graph"
                  icon={Maximize}
                  variant="secondary"
                  size="sm"
                  onClick={() => canvas.current?.fit()}
                />
              </div>
              <ul className={styles.legend} aria-label="Legend">
                {(["note", "missing", "tag", "task"] as const).map((kind) => (
                  <li key={kind}>
                    <KindMark kind={kind} />
                    {kindNames[kind]}
                  </li>
                ))}
              </ul>
            </>
          )}
          <p className={styles.hidden} role="status">
            {announcement}
          </p>
        </div>
        {!panelHidden && drawn !== null && (
          <GraphPanel
            graph={drawn}
            selected={selected}
            onSelect={select}
            onOpen={open}
            onCenter={(index) => canvas.current?.center(index)}
            onHide={() => {
              setPanelHidden(true);
            }}
          />
        )}
      </div>
    </Page>
  );
}

/** What a screen reader hears when a node is selected. */
function describe(graph: ViewGraph, index: number): string {
  const node = graph.nodes[index];
  const links = linksOf(graph, index);
  const where =
    node.kind === "note"
      ? node.folder === ""
        ? "note"
        : `note in ${node.folder}`
      : kindNames[node.kind].toLowerCase();
  return `${node.label}, ${where}. Links to ${String(links.out.length)}, linked from ${String(links.in.length)}.`;
}

function Page({
  actions,
  children,
}: {
  actions?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <div className={styles.page}>
      <PageHeader title="Graph" actions={actions} />
      <div className={styles.content}>{children}</div>
    </div>
  );
}
