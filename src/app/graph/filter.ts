import { tagRows } from "../notes/tags";
import { ancestors, isInside } from "../notes/tree";
import { keepNodes, type ViewGraph, within } from "./model";

// What the filters on the Graph page let through (M5-003). They only choose what is
// shown: the layout is made from the whole graph, so nodes keep their places.

export type Depth = 1 | 2 | 3;

export interface GraphFilter {
  text: string;
  /** Folders with everything below them; "" is the notes outside any folder. */
  folders: readonly string[];
  /** Without `#`; a tag also stands for the tags nested below it. */
  tags: readonly string[];
  /** Only nodes within `depth` links of one node. The name is kept for when the
   *  node is no longer shown. */
  near: { key: string; label: string; depth: Depth } | null;
}

export const NO_FILTER: GraphFilter = {
  text: "",
  folders: [],
  tags: [],
  near: null,
};

export const MAX_FILTER_TEXT = 200;

export function isFiltering(filter: GraphFilter): boolean {
  return (
    filter.text.trim() !== "" ||
    filter.folders.length > 0 ||
    filter.tags.length > 0 ||
    filter.near !== null
  );
}

/** The tags of the notes in the graph, with the notes' paths, nested as elsewhere. */
function tagsIn(full: ViewGraph) {
  const notes = new Map<number, string[]>();
  for (const { from, to } of full.edges) {
    const path = full.nodes[from].path;
    if (path === null || full.nodes[to].kind !== "tag") continue;
    const list = notes.get(to);
    if (list === undefined) notes.set(to, [path]);
    else list.push(path);
  }
  return tagRows(
    [...notes].map(([index, paths]) => ({
      tag: full.nodes[index].label.slice(1),
      notes: paths,
    })),
  );
}

const inFolder = (folder: string, chosen: string) =>
  chosen === "" ? folder === "" : folder !== "" && isInside(folder, chosen);

/**
 * The keys that fit the folder and tag filters, or null when neither is set. Both
 * choose notes; a tag, a task or a missing note stays with a note that fits.
 */
function scope(full: ViewGraph, filter: GraphFilter): Set<string> | null {
  if (filter.folders.length === 0 && filter.tags.length === 0) return null;
  const chosen = new Set(filter.tags.map((tag) => tag.toLowerCase()));
  const tagged = new Set(
    chosen.size === 0
      ? []
      : tagsIn(full)
          .filter((row) => chosen.has(row.tag.toLowerCase()))
          .flatMap((row) => row.notes),
  );
  const fits = full.nodes.map(
    (node) =>
      node.kind === "note" &&
      (filter.folders.length === 0 ||
        filter.folders.some((folder) => inFolder(node.folder, folder))) &&
      (chosen.size === 0 || (node.path !== null && tagged.has(node.path))),
  );
  const keys = new Set<string>();
  full.nodes.forEach((node, index) => {
    if (fits[index]) keys.add(node.key);
  });
  for (const { from, to } of full.edges) {
    if (fits[from] && full.nodes[to].kind !== "note")
      keys.add(full.nodes[to].key);
    if (fits[to] && full.nodes[from].kind !== "note")
      keys.add(full.nodes[from].key);
  }
  return keys;
}

export interface Filtered {
  graph: ViewGraph;
  /** Each node's place in the graph that was filtered, for its position. */
  places: readonly number[];
}

/**
 * The part of `shown` that fits every filter. `full` is the graph with all kinds, so
 * a tag filters also while tags are hidden. Null when nothing is filtered.
 */
export function filteredGraph(
  full: ViewGraph,
  shown: ViewGraph,
  filter: GraphFilter,
): Filtered | null {
  if (!isFiltering(filter)) return null;
  const { near } = filter;
  const inScope = scope(full, filter);
  const wanted = filter.text.trim().toLowerCase();
  let places = shown.nodes.map((_, index) => index);
  if (near !== null) {
    const center = shown.nodes.findIndex((node) => node.key === near.key);
    places =
      center < 0 ? [] : within(shown, center, near.depth).sort((a, b) => a - b);
  }
  places = places.filter((index) => {
    const { key, label } = shown.nodes[index];
    return (
      (inScope === null || inScope.has(key)) &&
      label.toLowerCase().includes(wanted)
    );
  });
  return { graph: keepNodes(shown, places), places };
}

/** The positions of the nodes that are left, as pairs. */
export function positionsAt(
  positions: Float32Array,
  places: readonly number[],
): Float32Array {
  const kept = new Float32Array(2 * places.length);
  places.forEach((place, at) => {
    kept[2 * at] = positions[2 * place];
    kept[2 * at + 1] = positions[2 * place + 1];
  });
  return kept;
}

const byName = (a: string, b: string) =>
  a.localeCompare(b, undefined, { sensitivity: "base" });

/** Every folder that holds notes, the folders above it and the chosen ones. */
export function folderChoices(
  full: ViewGraph,
  chosen: readonly string[],
): string[] {
  const found = new Set(chosen);
  for (const node of full.nodes) {
    if (node.kind !== "note" || node.path === null) continue;
    if (node.folder === "") found.add("");
    for (const folder of ancestors(node.path)) found.add(folder);
  }
  return [...found].sort(byName);
}

/** Every tag of the notes in the graph, the tags above it and the chosen ones. */
export function tagChoices(
  full: ViewGraph,
  chosen: readonly string[],
): string[] {
  const found = new Map<string, string>();
  for (const tag of [...chosen, ...tagsIn(full).map((row) => row.tag)]) {
    if (!found.has(tag.toLowerCase())) found.set(tag.toLowerCase(), tag);
  }
  return [...found.values()].sort(byName);
}

// Kept until the app restarts, for each project, and never written anywhere.
const remembered = new Map<string, GraphFilter>();

export function rememberedFilter(project: string): GraphFilter {
  return remembered.get(project) ?? NO_FILTER;
}

export function rememberFilter(project: string, filter: GraphFilter): void {
  if (isFiltering(filter)) {
    remembered.set(project, filter);
  } else {
    remembered.delete(project);
  }
}

export function forgetFilters(): void {
  remembered.clear();
}
