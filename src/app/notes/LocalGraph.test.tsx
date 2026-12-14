import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Router } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { type NoteGraph, noteGraph } from "../../lib/ipc/commands";
import { axeViolations } from "../../test/axe";
import { fakeCanvas } from "../../test/canvas";
import { takeGraphRequest } from "../graph/graphRequest";
import { LocalGraph } from "./LocalGraph";

vi.mock("../../lib/ipc/commands", () => ({ noteGraph: vi.fn() }));
vi.mock("../graph/layoutClient", async () => {
  const { runLayout } = await import("../graph/layout");
  class LayoutCancelled extends Error {}
  return {
    LayoutCancelled,
    layoutInWorker: vi.fn((request: Parameters<typeof runLayout>[0]) => ({
      result: Promise.resolve(runLayout(request)),
      cancel: () => {},
    })),
  };
});

// Plan links Seeds and a missing note; Seeds has a tag; a task links Plan.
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

let written: string[] = [];

beforeEach(() => {
  written = fakeCanvas().written;
  window.localStorage.clear();
  vi.mocked(noteGraph).mockReset();
  vi.mocked(noteGraph).mockResolvedValue(GRAPH);
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function show(
  path = "Plan.md",
  more: { onOpen?: (path: string) => void; onHide?: () => void } = {},
) {
  const memory = memoryLocation({ path: "/notes/Plan.md", record: true });
  const view = render(
    <Router hook={memory.hook}>
      <main>
        <LocalGraph
          path={path}
          onOpen={more.onOpen ?? vi.fn()}
          onHide={more.onHide ?? vi.fn()}
        />
      </main>
    </Router>,
  );
  return { memory, ...view };
}

const status = () => screen.getByRole("status").textContent;

test("the open note and its direct links are drawn beside the note", async () => {
  show();

  const canvas = await screen.findByRole("application", {
    name: "Local graph of Plan",
  });
  expect(
    screen.getByText("3 linked. Click or press Enter to open a note."),
  ).toBeDefined();
  expect(status()).toBe("Plan");
  await waitFor(() => {
    expect(written).toEqual(
      expect.arrayContaining(["Plan", "Seeds", "Later", "Water the seeds"]),
    );
  });
  expect(written).not.toContain("#garden");
  expect(canvas.getAttribute("aria-describedby")).not.toBeNull();
  expect(await axeViolations()).toEqual([]);
});

test("arrow keys move to a linked node, which Enter opens", async () => {
  const onOpen = vi.fn();
  show("Plan.md", { onOpen });
  const canvas = await screen.findByRole("application");

  // Enter on the open note itself does nothing.
  fireEvent.keyDown(canvas, { key: "Enter" });
  expect(onOpen).not.toHaveBeenCalled();

  for (const key of ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"]) {
    fireEvent.keyDown(canvas, { key });
    if (status() === "Seeds") break;
    // Back to the middle for the next direction.
    fireEvent.keyDown(canvas, {
      key: {
        ArrowLeft: "ArrowRight",
        ArrowRight: "ArrowLeft",
        ArrowUp: "ArrowDown",
        ArrowDown: "ArrowUp",
      }[key],
    });
  }
  expect(status()).toBe("Seeds");
  fireEvent.keyDown(canvas, { key: "Enter" });
  expect(onOpen).toHaveBeenCalledWith("Ideas/Seeds.md");
});

test("two steps reach the nodes linked to the linked ones; the choice is remembered", async () => {
  show();
  await screen.findByText("3 linked. Click or press Enter to open a note.");

  fireEvent.click(screen.getByRole("button", { name: "Two steps" }));

  expect(
    await screen.findByText("4 linked. Click or press Enter to open a note."),
  ).toBeDefined();
  expect(
    screen
      .getByRole("button", { name: "Two steps" })
      .getAttribute("aria-pressed"),
  ).toBe("true");
  expect(window.localStorage.getItem("liurium.notes.localGraphDeeper")).toBe(
    "true",
  );
});

test("a note without links, one not in the graph and a failed load each say so", async () => {
  const first = show("Old.md");
  expect(await screen.findByText("Nothing links here yet.")).toBeDefined();
  first.unmount();

  const second = show("New.md");
  expect(
    await screen.findByText(/This note is not in the graph/),
  ).toBeDefined();
  second.unmount();

  vi.mocked(noteGraph).mockRejectedValueOnce(new Error("x"));
  show();
  expect(
    await screen.findByText("The graph could not be loaded."),
  ).toBeDefined();
});

test("the graph is asked for again when another note opens", async () => {
  const view = show("Plan.md");
  await screen.findByText("3 linked. Click or press Enter to open a note.");
  expect(noteGraph).toHaveBeenCalledTimes(1);

  view.rerender(
    <Router hook={memoryLocation({ path: "/notes/Old.md" }).hook}>
      <main>
        <LocalGraph path="Old.md" onOpen={vi.fn()} onHide={vi.fn()} />
      </main>
    </Router>,
  );

  expect(await screen.findByText("Nothing links here yet.")).toBeDefined();
  expect(noteGraph).toHaveBeenCalledTimes(2);
  expect(status()).toBe("Old");
});

test("the note can be shown on the Graph page, and the column hidden", async () => {
  const onHide = vi.fn();
  const { memory } = show("Plan.md", { onHide });
  await screen.findByRole("application");

  fireEvent.click(screen.getByRole("button", { name: "Show in Graph" }));
  expect(memory.history).toContain("/graph");
  expect(takeGraphRequest()).toBe("note:Plan.md");

  fireEvent.click(screen.getByRole("button", { name: "Close local graph" }));
  expect(onHide).toHaveBeenCalled();
});
