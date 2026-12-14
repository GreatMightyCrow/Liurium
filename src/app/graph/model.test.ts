import { expect, test } from "vitest";
import type { NoteGraph } from "../../lib/ipc/commands";
import {
  countKinds,
  linksOf,
  neighbourhood,
  neighbourLists,
  viewGraph,
} from "./model";

// Plan links to Ideas/Seeds twice and to a missing note; Seeds has a tag; a task
// links Plan. Old.md links nothing.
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

test("nodes get keys, names without folder and .md, and their link weight", () => {
  const view = viewGraph(GRAPH);

  expect(
    view.nodes.map((node) => [
      node.key,
      node.label,
      node.folder,
      node.path,
      node.weight,
    ]),
  ).toEqual([
    ["note:Ideas/Seeds.md", "Seeds", "Ideas", "Ideas/Seeds.md", 3],
    ["note:Old.md", "Old", "", "Old.md", 0],
    ["note:Plan.md", "Plan", "", "Plan.md", 4],
    ["missing:Later", "Later", "", null, 1],
    ["tag:garden", "#garden", "", null, 1],
    ["task:t1", "Water the seeds", "", null, 1],
  ]);
  expect(view.edges).toEqual(GRAPH.edges);
});

test("hidden kinds leave with their links; notes always stay", () => {
  const view = viewGraph(GRAPH, { missing: false, tag: false, task: true });

  expect(view.nodes.map((node) => node.key)).toEqual([
    "note:Ideas/Seeds.md",
    "note:Old.md",
    "note:Plan.md",
    "task:t1",
  ]);
  expect(view.edges).toEqual([
    { from: 2, to: 0, count: 2 },
    { from: 3, to: 2, count: 1 },
  ]);
  expect(view.nodes[0].weight).toBe(2);
});

test("links that point outside the node list or at their own node are dropped", () => {
  const view = viewGraph({
    ...GRAPH,
    edges: [
      { from: 0, to: 99, count: 1 },
      { from: 1, to: 1, count: 1 },
      { from: 1, to: 2, count: 1 },
    ],
  });

  expect(view.edges).toEqual([{ from: 1, to: 2, count: 1 }]);
});

test("a node's links out and in are listed by name", () => {
  const view = viewGraph(GRAPH);

  expect(linksOf(view, 2)).toEqual({ out: [3, 0], in: [5] });
  expect(linksOf(view, 1)).toEqual({ out: [], in: [] });
  expect(neighbourLists(view)[2].sort()).toEqual([0, 3, 5]);
});

test("the neighbourhood holds the nodes within the depth, the center first", () => {
  const view = viewGraph(GRAPH);

  const one = neighbourhood(view, "note:Plan.md", 1);
  expect(one?.nodes.map((node) => node.key)).toEqual([
    "note:Plan.md",
    "note:Ideas/Seeds.md",
    "missing:Later",
    "task:t1",
  ]);
  expect(one?.edges).toEqual([
    { from: 0, to: 1, count: 2 },
    { from: 0, to: 2, count: 1 },
    { from: 3, to: 0, count: 1 },
  ]);
  expect(one?.nodes[0].weight).toBe(4);

  const two = neighbourhood(view, "note:Plan.md", 2);
  expect(two?.nodes.map((node) => node.key)).toContain("tag:garden");
  expect(two?.nodes.map((node) => node.key)).not.toContain("note:Old.md");

  expect(neighbourhood(view, "note:Old.md", 1)?.nodes).toHaveLength(1);
  expect(neighbourhood(view, "note:Gone.md", 1)).toBeNull();
});

test("kinds are counted for the header", () => {
  expect(countKinds(GRAPH)).toEqual({ note: 3, missing: 1, tag: 1, task: 1 });
});
