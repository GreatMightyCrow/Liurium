import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { Router } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import {
  getCurrentProject,
  type NoteGraph,
  noteGraph,
} from "../lib/ipc/commands";
import { CommandFailure } from "../lib/ipc/errors";
import { axeViolations } from "../test/axe";
import { fakeCanvas } from "../test/canvas";
import { requestGraphNode } from "./graph/graphRequest";
import { layoutInWorker } from "./graph/layoutClient";
import { GraphPage } from "./GraphPage";

vi.mock("../lib/ipc/commands", () => ({
  getCurrentProject: vi.fn(),
  noteGraph: vi.fn(),
  waitNoteChanges: vi.fn(() => new Promise(() => {})),
  checkNoteChanges: vi.fn(() => Promise.resolve()),
}));
vi.mock("./NotesPage", () => ({
  noteHref: (path: string) => `/notes/${path}`,
}));
// jsdom has no workers: the layout runs at once, in the test's thread.
vi.mock("./graph/layoutClient", async () => {
  const { runLayout } = await import("./graph/layout");
  class LayoutCancelled extends Error {}
  return {
    LayoutCancelled,
    layoutInWorker: vi.fn((request: Parameters<typeof runLayout>[0]) => ({
      result: Promise.resolve(runLayout(request)),
      cancel: () => {},
    })),
  };
});

const GRAPH: NoteGraph = {
  nodes: [
    { kind: "note", path: "Ideas/Seeds.md" },
    { kind: "note", path: "Old.md" },
    { kind: "note", path: "Plan.md" },
    { kind: "missing", path: "Later" },
    { kind: "tag", tag: "garden" },
    { kind: "task", id: "t1", title: "Water the seeds" },
  ],
  edges: [
    { from: 0, to: 4, count: 1 },
    { from: 2, to: 0, count: 2 },
    { from: 2, to: 3, count: 1 },
    { from: 5, to: 2, count: 1 },
  ],
  truncated: false,
  ambiguousLinks: 0,
  tasksUnreadable: false,
};

/** What the canvas was asked to write, in order. */
let written: string[] = [];

beforeEach(() => {
  written = fakeCanvas().written;
  window.localStorage.clear();
  vi.mocked(getCurrentProject).mockResolvedValue({
    state: "open",
    project: {
      id: "p",
      name: "P",
      folder: "C:\\P",
      readOnly: false,
      syncedBy: null,
    },
  });
  vi.mocked(noteGraph).mockResolvedValue(GRAPH);
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const location = () => memoryLocation({ path: "/graph", record: true });

function open(memory = location()) {
  render(
    <Router hook={memory.hook}>
      <main>
        <GraphPage />
      </main>
    </Router>,
  );
  return memory;
}

const drawing = () =>
  screen.findByRole("application", { name: "Graph of 3 notes" });
const panel = () =>
  screen.getByRole("complementary", { name: "Selected node" });

test("the open project's graph is drawn, and the panel lists the selected node's links", async () => {
  open();
  const canvas = await drawing();

  expect(screen.getByText("3 notes · 4 links")).toBeDefined();
  const legend = screen.getByRole("list", { name: "Legend" });
  expect(
    within(legend)
      .getAllByRole("listitem")
      .map((item) => item.textContent),
  ).toEqual(["Note", "Missing note", "Tag", "Task"]);
  expect(within(panel()).getByText(/Select a node/)).toBeDefined();
  await waitFor(() => {
    expect(written).toContain("Plan");
  });

  // The first arrow key selects the most linked node.
  act(() => {
    canvas.focus();
  });
  fireEvent.keyDown(canvas, { key: "ArrowRight" });

  expect(within(panel()).getByRole("heading", { name: "Plan" })).toBeDefined();
  const out = within(panel()).getByRole("region", { name: "Links to" });
  expect(
    within(out)
      .getAllByRole("button")
      .map((button) => button.textContent),
  ).toEqual(["Laternot created", "SeedsIdeas"]);
  const incoming = within(panel()).getByRole("region", { name: "Linked from" });
  expect(within(incoming).getByRole("button").textContent).toBe(
    "Water the seedsTask",
  );
  expect(
    screen
      .getByText("Plan, note. Links to 2, linked from 1.")
      .getAttribute("role"),
  ).toBe("status");
  expect(await axeViolations()).toEqual([]);
});

test("a link in the panel selects its node; Open note and Enter open the note", async () => {
  const memory = open();
  const canvas = await drawing();
  fireEvent.keyDown(canvas, { key: "ArrowRight" });

  fireEvent.click(within(panel()).getByRole("button", { name: /^Seeds/ }));
  expect(within(panel()).getByRole("heading", { name: "Seeds" })).toBeDefined();
  expect(within(panel()).getByText("Ideas")).toBeDefined();

  fireEvent.click(within(panel()).getByRole("button", { name: "Open note" }));
  expect(memory.history[memory.history.length - 1]).toBe(
    "/notes/Ideas/Seeds.md",
  );

  fireEvent.click(within(panel()).getByRole("button", { name: /^#garden/ }));
  expect(within(panel()).getByText("Tag")).toBeDefined();
  expect(
    within(panel()).queryByRole("button", { name: "Open note" }),
  ).toBeNull();
  fireEvent.keyDown(canvas, { key: "Enter" });
  expect(memory.history[memory.history.length - 1]).toBe(
    "/notes/Ideas/Seeds.md",
  );

  fireEvent.keyDown(canvas, { key: "Escape" });
  expect(within(panel()).getByText(/Select a node/)).toBeDefined();
});

test("Enter on the canvas opens the selected note", async () => {
  const memory = open();
  const canvas = await drawing();
  fireEvent.keyDown(canvas, { key: "ArrowRight" });
  fireEvent.keyDown(canvas, { key: "Enter" });

  expect(memory.history[memory.history.length - 1]).toBe("/notes/Plan.md");
});

test("a kind can be hidden, and it stays hidden on the next visit", async () => {
  open();
  await drawing();
  const tags = screen.getByRole("button", { name: "Tags" });
  expect(tags.getAttribute("aria-pressed")).toBe("true");

  fireEvent.click(tags);
  await waitFor(() => {
    expect(vi.mocked(layoutInWorker).mock.lastCall?.[0].radii).toHaveLength(5);
  });
  expect(
    screen.getByRole("button", { name: "Tags" }).getAttribute("aria-pressed"),
  ).toBe("false");
  const canvas = await drawing();
  fireEvent.keyDown(canvas, { key: "ArrowRight" });
  fireEvent.click(within(panel()).getByRole("button", { name: /^Seeds/ }));
  expect(within(panel()).queryByRole("button", { name: /#garden/ })).toBeNull();

  cleanup();
  open();
  await drawing();
  const again = screen.getByRole("button", { name: "Tags" });
  expect(again.getAttribute("aria-pressed")).toBe("false");
  fireEvent.click(again);
});

test("the panel can be hidden and shown again, and the choice is remembered", async () => {
  open();
  await drawing();

  fireEvent.click(within(panel()).getByRole("button", { name: "Hide panel" }));
  expect(screen.queryByRole("complementary")).toBeNull();
  expect(window.localStorage.getItem("liurium.graph.panelHidden")).toBe("true");

  fireEvent.click(screen.getByRole("button", { name: "Show panel" }));
  expect(panel()).toBeDefined();
  expect(window.localStorage.getItem("liurium.graph.panelHidden")).toBe(
    "false",
  );
});

test("note names are drawn and listed as text, never as markup", async () => {
  const hostile = "<img src=x onerror=alert(1)>";
  vi.mocked(noteGraph).mockResolvedValue({
    ...GRAPH,
    nodes: [{ kind: "note", path: `${hostile}.md` }, ...GRAPH.nodes.slice(1)],
  });
  open();
  const canvas = await drawing();
  await waitFor(() => {
    expect(written).toContain(hostile);
  });
  fireEvent.keyDown(canvas, { key: "ArrowRight" });
  fireEvent.click(
    within(panel()).getByRole("button", { name: new RegExp("^<img") }),
  );

  expect(within(panel()).getByRole("heading", { level: 2 }).textContent).toBe(
    hostile,
  );
  expect(document.querySelector("img")).toBeNull();
});

test("a cut graph, unreadable tasks and unclear links are said above the drawing", async () => {
  vi.mocked(noteGraph).mockResolvedValue({
    ...GRAPH,
    truncated: true,
    tasksUnreadable: true,
    ambiguousLinks: 2,
  });
  open();
  await drawing();

  expect(
    screen.getByText(
      "This project is large, so the graph shows the 6 nodes with the most links.",
    ),
  ).toBeDefined();
  expect(
    screen.getByText("The tasks could not be read, so the graph shows none."),
  ).toBeDefined();
  expect(
    screen.getByText("2 links fit more than one note and are not drawn."),
  ).toBeDefined();
});

test("a node chosen in a note's local graph is selected when the page opens", async () => {
  requestGraphNode("note:Old.md");
  open();
  await drawing();

  expect(
    await within(panel()).findByRole("heading", { name: "Old" }),
  ).toBeDefined();
});

test("without a project it says so and leads to Projects", async () => {
  vi.mocked(getCurrentProject).mockResolvedValue({ state: "none" });
  const memory = open();

  fireEvent.click(
    await screen.findByRole("button", { name: "Go to Projects" }),
  );

  expect(memory.history).toContain("/projects");
});

test("a failed load, a failed layout and an empty project each say so", async () => {
  vi.mocked(noteGraph).mockRejectedValueOnce(
    new CommandFailure("note_graph", { kind: "internal" }),
  );
  open();
  expect(
    await screen.findByText("The graph could not be loaded"),
  ).toBeDefined();
  cleanup();

  vi.mocked(layoutInWorker).mockImplementationOnce(() => ({
    result: Promise.reject(new Error("x")),
    cancel: () => {},
  }));
  open();
  expect(
    await screen.findByText("The graph could not be arranged"),
  ).toBeDefined();
  cleanup();

  vi.mocked(noteGraph).mockResolvedValueOnce({
    ...GRAPH,
    nodes: [],
    edges: [],
  });
  open();
  expect(await screen.findByText("Nothing to draw yet")).toBeDefined();
});

test("the panel's width can be changed while it shows", async () => {
  open();
  await drawing();
  fireEvent.keyDown(screen.getByRole("separator", { name: "Panel width" }), {
    key: "ArrowLeft",
  });
  expect(
    document
      .querySelector<HTMLElement>('[data-columns="graph-panel"]')
      ?.style.getPropertyValue("--width-graph-panel"),
  ).toBe("336px");
  fireEvent.click(within(panel()).getByRole("button", { name: "Hide panel" }));
  expect(screen.queryByRole("separator")).toBeNull();
});
