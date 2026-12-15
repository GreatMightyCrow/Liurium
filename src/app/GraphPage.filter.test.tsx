import {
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
import { axeViolations } from "../test/axe";
import { fakeCanvas } from "../test/canvas";
import { forgetFilters } from "./graph/filter";
import { requestGraphNode } from "./graph/graphRequest";
import { runLayout } from "./graph/layout";
import { layoutInWorker } from "./graph/layoutClient";
import { viewGraph } from "./graph/model";
import { bounds, fitCamera, nodeRadius } from "./graph/view";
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
  const { runLayout: run } = await import("./graph/layout");
  class LayoutCancelled extends Error {}
  return {
    LayoutCancelled,
    layoutInWorker: vi.fn((request: Parameters<typeof run>[0]) => ({
      result: Promise.resolve(run(request)),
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

const inProject = (id: string) => {
  vi.mocked(getCurrentProject).mockResolvedValue({
    state: "open",
    project: {
      id,
      name: "P",
      folder: "C:\\P",
      readOnly: false,
      syncedBy: null,
    },
  });
};

beforeEach(() => {
  fakeCanvas();
  HTMLElement.prototype.setPointerCapture = () => {};
  window.localStorage.clear();
  forgetFilters();
  vi.mocked(layoutInWorker).mockClear();
  inProject("p");
  vi.mocked(noteGraph).mockResolvedValue(GRAPH);
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function open() {
  render(
    <Router hook={memoryLocation({ path: "/graph" }).hook}>
      <main>
        <GraphPage />
      </main>
    </Router>,
  );
  return screen.findByRole("application", { name: "Graph of 3 notes" });
}

const bar = () =>
  within(screen.getByRole("search", { name: "Filter the graph" }));
const counted = () => bar().getByRole("status").textContent;
const field = () => bar().getByRole("searchbox", { name: "Filter by text" });
const type = (text: string) =>
  fireEvent.change(field(), { target: { value: text } });
const panel = () =>
  within(screen.getByRole("complementary", { name: "Selected node" }));

async function choose(menu: string | RegExp, role: string, item: string) {
  fireEvent.click(bar().getByRole("button", { name: menu }));
  fireEvent.click(await screen.findByRole(role, { name: item }));
}
const closeMenu = async () => {
  fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
  await waitFor(() => {
    expect(screen.queryByRole("menu")).toBeNull();
  });
};

test("text narrows the graph without laying it out again, and clearing restores it", async () => {
  await open();
  expect(counted()).toBe("");
  expect(bar().queryByRole("button", { name: "Clear filters" })).toBeNull();

  type("seeds");
  expect(counted()).toBe("2 of 6 nodes");
  expect(await axeViolations()).toEqual([]);

  fireEvent.click(bar().getByRole("button", { name: "Clear filters" }));
  expect(counted()).toBe("");
  expect(document.activeElement).toBe(field());
  expect((field() as HTMLInputElement).value).toBe("");
  expect(layoutInWorker).toHaveBeenCalledTimes(1);
});

test("a node that is left stays where it was drawn, also when the filter row grows", async () => {
  let resized = () => {};
  vi.stubGlobal(
    "ResizeObserver",
    class {
      constructor(callback: () => void) {
        resized = callback;
      }
      observe() {
        resized();
      }
      disconnect() {}
    },
  );
  const canvas = await open();
  // Where Plan is while the whole graph is fitted into the 800 × 600 drawing.
  const request = vi.mocked(layoutInWorker).mock.lastCall?.[0];
  if (request === undefined) throw new Error("no layout");
  const positions = runLayout(request);
  const camera = fitCamera(
    bounds(
      positions,
      Float32Array.from(viewGraph(GRAPH).nodes, (node) => nodeRadius(node)),
    ),
    800,
    600,
    48,
  );
  const at = {
    button: 0,
    pointerId: 1,
    clientX: positions[4] * camera.k + camera.x,
    clientY: positions[5] * camera.k + camera.y,
  };

  type("plan");
  // A longer count wraps into a second line and takes height from the drawing.
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(576);
  resized();
  fireEvent.pointerDown(canvas, at);
  fireEvent.pointerUp(canvas, at);

  expect(panel().getByRole("heading", { name: "Plan" })).toBeDefined();
});

test("a folder and a tag narrow the graph, several filters together", async () => {
  await open();

  await choose("In folder", "menuitemcheckbox", "Not in a folder");
  await closeMenu();
  expect(counted()).toBe("4 of 6 nodes");
  expect(bar().getByRole("button", { name: "In folder (1)" })).toBeDefined();

  await choose("With tag", "menuitemcheckbox", "#garden");
  await closeMenu();
  expect(counted()).toBe("No node fits these filters.");
  expect(screen.getByText("Nothing fits these filters")).toBeDefined();

  await choose("In folder (1)", "menuitemcheckbox", "Not in a folder");
  await closeMenu();
  expect(counted()).toBe("2 of 6 nodes");
  expect(screen.queryByText("Nothing fits these filters")).toBeNull();
});

test("nearby goes around the selected node, stays there, and can be moved", async () => {
  const canvas = await open();
  fireEvent.click(bar().getByRole("button", { name: "Nearby" }));
  const note = await screen.findByRole("menuitem", {
    name: "Select a node first",
  });
  expect(note.getAttribute("aria-disabled")).toBe("true");
  await closeMenu();

  fireEvent.keyDown(canvas, { key: "ArrowRight" });
  await choose("Nearby", "menuitemradio", "1 link away");
  expect(counted()).toBe("4 of 6 nodes, within 1 link of Plan");

  fireEvent.click(panel().getByRole("button", { name: /^Seeds/ }));
  expect(counted()).toBe("4 of 6 nodes, within 1 link of Plan");
  expect(
    panel().getByText("1 more link is hidden by the filters."),
  ).toBeDefined();
  expect(
    screen.getByText(
      "Seeds, note in Ideas. Links to 0, linked from 1. 1 more link is hidden by the filters.",
    ),
  ).toBeDefined();

  await choose("Nearby (1 link)", "menuitemradio", "Up to 2 links");
  expect(counted()).toBe("5 of 6 nodes, within 2 links of Plan");
  await choose("Nearby (2 links)", "menuitem", "Go around Seeds instead");
  expect(counted()).toBe("5 of 6 nodes, within 2 links of Seeds");
  await choose("Nearby (2 links)", "menuitemradio", "Any distance");
  expect(counted()).toBe("");
});

test("a node that nearby goes around and that is hidden by its kind is named", async () => {
  const canvas = await open();
  fireEvent.keyDown(canvas, { key: "ArrowRight" });
  fireEvent.click(panel().getByRole("button", { name: /^Water/ }));
  await choose("Nearby", "menuitemradio", "1 link away");
  expect(counted()).toBe("2 of 6 nodes, within 1 link of Water the seeds");

  fireEvent.click(screen.getByRole("button", { name: "Tasks" }));
  await waitFor(() => {
    expect(counted()).toBe(
      "Water the seeds is not shown, so nothing is near it.",
    );
  });
  fireEvent.click(screen.getByRole("button", { name: "Tasks" }));
  await waitFor(() => {
    expect(counted()).toMatch(/^2 of 6/);
  });
});

test("filters stay on the next visit, for this project only", async () => {
  await open();
  type("seeds");
  cleanup();

  await open();
  expect(counted()).toBe("2 of 6 nodes");
  cleanup();

  inProject("other");
  await open();
  expect(counted()).toBe("");
});

test("a note shown from elsewhere clears filters that hide it, and only those", async () => {
  await open();
  type("seeds");
  cleanup();

  requestGraphNode("note:Ideas/Seeds.md");
  await open();
  expect(panel().getByRole("heading", { name: "Seeds" })).toBeDefined();
  expect(counted()).toBe("2 of 6 nodes");
  cleanup();

  requestGraphNode("note:Old.md");
  await open();
  expect(panel().getByRole("heading", { name: "Old" })).toBeDefined();
  expect(counted()).toBe("");
  const said = "The filters hid Old, so they were cleared.";
  expect(screen.getByText(said)).toBeDefined();
  expect(
    screen.getByText(`${said} Old, note. Links to 0, linked from 0.`),
  ).toBeDefined();

  type("plan");
  expect(screen.queryByText(said)).toBeNull();
  cleanup();

  requestGraphNode("note:Gone.md");
  await open();
  expect(
    screen.getAllByText(/^That note is not in the graph\./)[0],
  ).toBeDefined();
  expect(counted()).toBe("1 of 6 nodes");
});
