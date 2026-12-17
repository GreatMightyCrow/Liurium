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
import { Divider } from "../ui/Divider";
import { IconButton } from "../ui/IconButton";
import { PageHeader } from "../ui/PageHeader";
import { EmptyState, ErrorState, LoadingState } from "../ui/StateView";
import { commandErrorMessage } from "./commandErrorMessage";
import {
  filteredGraph,
  folderChoices,
  type GraphFilter,
  NO_FILTER,
  positionsAt,
  rememberedFilter,
  rememberFilter,
  tagChoices,
} from "./graph/filter";
import { GraphCanvas, type GraphCanvasHandle } from "./graph/GraphCanvas";
import { GraphFilterBar } from "./graph/GraphFilterBar";
import { takeGraphRequest } from "./graph/graphRequest";
import { GraphPanel, hiddenText } from "./graph/GraphPanel";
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
import { useColumn, useLayoutChoice } from "./layoutChoice";
import { noteHref } from "./NotesPage";
import { useNoteChanges } from "./notes/useNoteChanges";
import styles from "./GraphPage.module.css";

type Loaded =
  | { status: "loading" }
  | { status: "noProject" }
  | { status: "failed"; error: CommandError }
  | { status: "ready"; project: string; graph: NoteGraph };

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
    return {
      status: "ready",
      project: current.project.id,
      graph: await noteGraph(),
    };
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

/** What to say about a note that was asked for with "Show in Graph", if anything. */
function arrive(
  key: string,
  graph: NoteGraph,
  filter: GraphFilter,
): { filter: GraphFilter; said: string } {
  const full = viewGraph(graph);
  const node = full.nodes.find((one) => one.key === key);
  if (node === undefined) {
    return {
      filter,
      said: "That note is not in the graph. A note shows once it is saved, and a very large project keeps only its most linked notes.",
    };
  }
  const left = filteredGraph(full, viewGraph(graph, chosenShown), filter);
  return left === null || left.graph.nodes.some((one) => one.key === key)
    ? { filter, said: "" }
    : {
        filter: NO_FILTER,
        said: `The filters hid ${node.label}, so they were cleared.`,
      };
}

// The open project's notes and how they link (M5-002), drawn from the graph Rust
// builds (M5-001). A side panel lists the selected node's links and can be hidden.
// Filters (M5-003) hide nodes without laying the graph out again.
export function GraphPage() {
  const [loaded, setLoaded] = useState<Loaded>({ status: "loading" });
  const [version, setVersion] = useState(0);
  const [shown, setShown] = useState<Shown>(chosenShown);
  const [panelColumn, panelWidth] = useColumn("graph-panel");
  const [panelHidden, setPanelHidden] = useLayoutChoice(
    "liurium.graph.panelHidden",
    false,
  );
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [filter, setFilter] = useState<GraphFilter>(NO_FILTER);
  /** Said once about a note asked for from elsewhere, until something changes. */
  const [arrival, setArrival] = useState("");
  const canvas = useRef<GraphCanvasHandle>(null);
  const filterField = useRef<HTMLInputElement>(null);
  const hintId = useId();
  const [, navigate] = useLocation();

  useEffect(() => {
    let current = true;
    void loadGraph().then((next) => {
      if (!current) return;
      setLoaded(next);
      // A note chosen on the Notes page ("Show in Graph") is selected here.
      const wanted = takeGraphRequest();
      if (wanted !== null) setSelectedKey(wanted);
      if (next.status !== "ready") return;
      const kept = rememberedFilter(next.project);
      if (wanted === null) {
        setFilter(kept);
        return;
      }
      const arrived = arrive(wanted, next.graph, kept);
      rememberFilter(next.project, arrived.filter);
      setFilter(arrived.filter);
      setArrival(arrived.said);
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
  const full = useMemo(
    () => (loaded.status === "ready" ? viewGraph(loaded.graph) : null),
    [loaded],
  );
  const placed = useGraphLayout(view);
  const whole: ViewGraph | null =
    placed.status === "ready" ? placed.graph : null;
  const layout = placed.status === "ready" ? placed.positions : null;
  const filtered = useMemo(
    () =>
      full === null || whole === null
        ? null
        : filteredGraph(full, whole, filter),
    [full, whole, filter],
  );
  const drawn = filtered?.graph ?? whole;
  const positions = useMemo(
    () =>
      layout === null || filtered === null
        ? layout
        : positionsAt(layout, filtered.places),
    [layout, filtered],
  );
  const choices = useMemo(
    () =>
      full === null
        ? null
        : {
            folders: folderChoices(full, filter.folders),
            tags: tagChoices(full, filter.tags),
          },
    [full, filter.folders, filter.tags],
  );
  const selected = useMemo(() => {
    if (drawn === null || selectedKey === null) return null;
    const index = drawn.nodes.findIndex((node) => node.key === selectedKey);
    return index < 0 ? null : index;
  }, [drawn, selectedKey]);

  const select = useCallback(
    (index: number | null) => {
      setArrival("");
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

  const { graph, project } = loaded;
  const changeFilter = (next: GraphFilter) => {
    rememberFilter(project, next);
    setFilter(next);
    setArrival("");
    // The button that cleared them is gone; focus stays with the filters.
    if (next === NO_FILTER) filterField.current?.focus();
  };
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

  if (arrival !== "") {
    notices.push(arrival);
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

  // Links of the selected node whose other end the filters hide.
  let hiddenLinks = 0;
  if (filtered !== null && whole !== null && selected !== null) {
    const all = linksOf(whole, filtered.places[selected]);
    const left = linksOf(filtered.graph, selected);
    hiddenLinks =
      all.out.length + all.in.length - left.out.length - left.in.length;
  }
  const announcement = [
    arrival,
    drawn === null || selected === null
      ? ""
      : describe(drawn, selected, hiddenLinks),
  ]
    .filter((part) => part !== "")
    .join(" ");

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
      {whole !== null && whole.nodes.length > 0 && choices !== null && (
        <div className={styles.filters}>
          <GraphFilterBar
            filter={filter}
            folders={choices.folders}
            tags={choices.tags}
            selected={
              drawn === null || selected === null ? null : drawn.nodes[selected]
            }
            shown={drawn?.nodes.length ?? 0}
            total={whole.nodes.length}
            nearGone={
              filter.near !== null &&
              !whole.nodes.some((node) => node.key === filter.near?.key)
            }
            field={filterField}
            onChange={changeFilter}
          />
        </div>
      )}
      <div className={styles.work} {...panelWidth}>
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
          {whole !== null &&
            whole.nodes.length > 0 &&
            drawn !== null &&
            layout !== null &&
            positions !== null && (
              <>
                <GraphCanvas
                  handle={canvas}
                  graph={drawn}
                  positions={positions}
                  layout={layout}
                  selected={selected}
                  onSelect={select}
                  onOpen={open}
                  label={`Graph of ${count(kinds.note, "note", "notes")}`}
                  describedBy={hintId}
                />
                {drawn.nodes.length === 0 && (
                  <div className={styles.nothing}>
                    <EmptyState
                      icon={Waypoints}
                      title="Nothing fits these filters"
                      description="Change or clear the filters above to see the graph again."
                    />
                  </div>
                )}
                <p id={hintId} className={styles.hint}>
                  Click a node to select it, double-click or Enter to open a
                  note. Arrow keys move between linked nodes; plus, minus and 0
                  zoom.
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
          <Divider label="Panel width" column={panelColumn} of="after" />
        )}
        {!panelHidden && drawn !== null && (
          <GraphPanel
            graph={drawn}
            selected={selected}
            hiddenLinks={hiddenLinks}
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
function describe(
  graph: ViewGraph,
  index: number,
  hiddenLinks: number,
): string {
  const node = graph.nodes[index];
  const links = linksOf(graph, index);
  const where =
    node.kind === "note"
      ? node.folder === ""
        ? "note"
        : `note in ${node.folder}`
      : kindNames[node.kind].toLowerCase();
  return `${node.label}, ${where}. Links to ${String(links.out.length)}, linked from ${String(links.in.length)}.${hiddenLinks > 0 ? ` ${hiddenText(hiddenLinks)}` : ""}`;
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
