import { beforeEach, expect, test } from "vitest";
import type { NoteGraph } from "../../lib/ipc/commands";
import {
  filteredGraph,
  folderChoices,
  forgetFilters,
  type GraphFilter,
  isFiltering,
  NO_FILTER,
  positionsAt,
  rememberedFilter,
  rememberFilter,
  tagChoices,
} from "./filter";
import { allShown, type Shown, viewGraph } from "./model";

// A chain Home → Plan → Seeds → Soil, and Old on its own. Seeds carries #garden/beds,
// Soil #Work; Plan leads to a missing note; a task links Soil.
const GRAPH: NoteGraph = {
  nodes: [
    { kind: "note", path: "Home.md" },
    { kind: "note", path: "Ideas/Deep/Soil.md" },
    { kind: "note", path: "Ideas/Seeds.md" },
    { kind: "note", path: "Ideas2/Old.md" },
    { kind: "note", path: "Work/Plan.md" },
    { kind: "missing", path: "Ideas/Later" },
    { kind: "tag", tag: "garden/beds" },
    { kind: "tag", tag: "Work" },
    { kind: "task", id: "t1", title: "Water the soil" },
  ],
  edges: [
    { from: 0, to: 4, count: 1 },
    { from: 1, to: 7, count: 1 },
    { from: 2, to: 1, count: 3 },
    { from: 2, to: 6, count: 1 },
    { from: 4, to: 2, count: 1 },
    { from: 4, to: 5, count: 1 },
    { from: 8, to: 1, count: 1 },
  ],
  truncated: false,
  ambiguousLinks: 0,
  tasksUnreadable: false,
};
const FULL = viewGraph(GRAPH);

const left = (filter: Partial<GraphFilter>, shown: Shown = allShown) =>
  filteredGraph(FULL, viewGraph(GRAPH, shown), { ...NO_FILTER, ...filter })
    ?.graph.nodes.map((node) => node.label)
    .sort();
const near = (key: string, depth: 1 | 2 | 3) => ({ key, label: "x", depth });

beforeEach(forgetFilters);

test("nothing set, or only spaces, filters nothing", () => {
  expect(left({})).toBeUndefined();
  expect(left({ text: "  " })).toBeUndefined();
  expect(isFiltering({ ...NO_FILTER, folders: [""] })).toBe(true);
});

test("text finds every kind of node by its name, in either case", () => {
  expect(left({ text: " SOIL " })).toEqual(["Soil", "Water the soil"]);
  expect(left({ text: "#work" })).toEqual(["#Work"]);
  // The folder is not part of the name.
  expect(left({ text: "ideas" })).toEqual([]);
});

test("a folder holds what is below it, with the other nodes linked to its notes", () => {
  expect(left({ folders: ["Ideas"] })).toEqual([
    "#Work",
    "#garden/beds",
    "Seeds",
    "Soil",
    "Water the soil",
  ]);
  expect(left({ folders: ["Ideas/Deep"] })).toEqual([
    "#Work",
    "Soil",
    "Water the soil",
  ]);
  // A missing note goes by the note that asks for it, not by its own folder.
  expect(left({ folders: ["Work"] })).toEqual(["Later", "Plan"]);
  expect(left({ folders: [""] })).toEqual(["Home"]);
  expect(left({ folders: ["", "Ideas2"] })).toEqual(["Home", "Old"]);
});

test("a tag stands for the tags below it, in either case, also while tags are hidden", () => {
  expect(left({ tags: ["Garden"] })).toEqual(["#garden/beds", "Seeds"]);
  expect(
    left({ tags: ["garden", "work"] }, { ...allShown, tag: false }),
  ).toEqual(["Seeds", "Soil", "Water the soil"]);
});

test("nearby goes both ways, as far as chosen, and only over nodes that are shown", () => {
  expect(left({ near: near("note:Ideas/Seeds.md", 1) })).toEqual([
    "#garden/beds",
    "Plan",
    "Seeds",
    "Soil",
  ]);
  expect(left({ near: near("note:Home.md", 3) })).toEqual([
    "#garden/beds",
    "Home",
    "Later",
    "Plan",
    "Seeds",
    "Soil",
  ]);
  expect(left({ near: near("tag:Work", 1) })).toEqual(["#Work", "Soil"]);
  expect(
    left({ near: near("tag:Work", 1) }, { ...allShown, tag: false }),
  ).toEqual([]);
  expect(left({ near: near("note:Gone.md", 2) })).toEqual([]);
});

test("a node must fit every filter", () => {
  expect(
    left({
      text: "s",
      folders: ["Ideas"],
      near: near("note:Ideas/Seeds.md", 1),
    }),
  ).toEqual(["#garden/beds", "Seeds", "Soil"]);
  expect(left({ folders: ["Work"], tags: ["garden"] })).toEqual([]);
});

test("what is left keeps its order, its size, its links and its position", () => {
  const filtered = filteredGraph(FULL, FULL, {
    ...NO_FILTER,
    near: near("note:Ideas/Deep/Soil.md", 1),
  });

  expect(filtered?.places).toEqual([1, 2, 7, 8]);
  expect(filtered?.graph.nodes[1]).toBe(FULL.nodes[2]);
  expect(filtered?.graph.edges).toEqual([
    { from: 0, to: 2, count: 1 },
    { from: 1, to: 0, count: 3 },
    { from: 3, to: 0, count: 1 },
  ]);
  const positions = Float32Array.from({ length: 18 }, (_, at) => at);
  expect([...positionsAt(positions, [1, 8])]).toEqual([2, 3, 16, 17]);
});

test("the choices are the folders and tags with notes, those above, and the chosen ones", () => {
  expect(folderChoices(FULL, ["Gone"])).toEqual([
    "",
    "Gone",
    "Ideas",
    "Ideas/Deep",
    "Ideas2",
    "Work",
  ]);
  expect(tagChoices(FULL, ["gone", "WORK"])).toEqual([
    "garden",
    "garden/beds",
    "gone",
    "WORK",
  ]);
});

test("filters are remembered for their project only", () => {
  rememberFilter("a", { ...NO_FILTER, text: "x" });

  expect(rememberedFilter("a").text).toBe("x");
  expect(rememberedFilter("b")).toBe(NO_FILTER);
  rememberFilter("a", NO_FILTER);
  expect(rememberedFilter("a")).toBe(NO_FILTER);
});
