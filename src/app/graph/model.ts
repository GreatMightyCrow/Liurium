import type { GraphNode, NoteGraph } from "../../lib/ipc/commands";

export type NodeKind = GraphNode["kind"];

/** A node as the graph views draw and list it. */
export interface ViewNode {
  /** Stable across loads: the kind and the path, tag or task id. */
  key: string;
  kind: NodeKind;
  /** Name without folder and `.md`, `#tag`, or the task's title. Untrusted text. */
  label: string;
  /** The note's folder, or "" (also for tags and tasks). */
  folder: string;
  /** The note to open, only for notes that exist. */
  path: string | null;
  /** Sum of the link counts at this node; sets its size and its label's rank. */
  weight: number;
}

export interface ViewEdge {
  /** Places in `nodes`; links lead from `from` to `to`. */
  from: number;
  to: number;
  count: number;
}

export interface ViewGraph {
  nodes: ViewNode[];
  edges: ViewEdge[];
}

/** Which kinds besides notes are shown. Notes always are. */
export interface Shown {
  missing: boolean;
  tag: boolean;
  task: boolean;
}

export const allShown: Shown = { missing: true, tag: true, task: true };

function splitPath(path: string): { folder: string; name: string } {
  const cut = path.lastIndexOf("/");
  const name = cut < 0 ? path : path.slice(cut + 1);
  return {
    folder: cut < 0 ? "" : path.slice(0, cut),
    name: name.toLowerCase().endsWith(".md") ? name.slice(0, -3) : name,
  };
}

function viewNode(node: GraphNode): Omit<ViewNode, "weight"> {
  switch (node.kind) {
    case "note": {
      const { folder, name } = splitPath(node.path);
      return {
        key: `note:${node.path}`,
        kind: "note",
        label: name,
        folder,
        path: node.path,
      };
    }
    case "missing": {
      const { folder, name } = splitPath(node.path);
      return {
        key: `missing:${node.path}`,
        kind: "missing",
        label: name,
        folder,
        path: null,
      };
    }
    case "tag":
      return {
        key: `tag:${node.tag}`,
        kind: "tag",
        label: `#${node.tag}`,
        folder: "",
        path: null,
      };
    case "task":
      return {
        key: `task:${node.id}`,
        kind: "task",
        label: node.title,
        folder: "",
        path: null,
      };
  }
}

/**
 * The graph from Rust with the hidden kinds left out. Edges whose ends are
 * gone go too; edges that point outside the node list are dropped (Rust never
 * sends them, but the data crosses a boundary).
 */
export function viewGraph(
  graph: NoteGraph,
  shown: Shown = allShown,
): ViewGraph {
  const place = new Map<number, number>();
  const nodes: ViewNode[] = [];
  graph.nodes.forEach((node, index) => {
    if (node.kind !== "note" && !shown[node.kind]) {
      return;
    }
    place.set(index, nodes.length);
    nodes.push({ ...viewNode(node), weight: 0 });
  });
  const edges: ViewEdge[] = [];
  for (const edge of graph.edges) {
    const from = place.get(edge.from);
    const to = place.get(edge.to);
    if (from === undefined || to === undefined || from === to) {
      continue;
    }
    edges.push({ from, to, count: edge.count });
    nodes[from].weight += edge.count;
    nodes[to].weight += edge.count;
  }
  return { nodes, edges };
}

/** The node's links: the nodes it leads to and the nodes that lead to it. */
export function linksOf(
  graph: ViewGraph,
  index: number,
): { out: number[]; in: number[] } {
  const out: number[] = [];
  const incoming: number[] = [];
  for (const edge of graph.edges) {
    if (edge.from === index) out.push(edge.to);
    if (edge.to === index) incoming.push(edge.from);
  }
  const byName = (a: number, b: number) =>
    graph.nodes[a].label.localeCompare(graph.nodes[b].label);
  return { out: out.sort(byName), in: incoming.sort(byName) };
}

/** Each node's neighbours in either direction. */
export function neighbourLists(graph: ViewGraph): number[][] {
  const lists: number[][] = graph.nodes.map(() => []);
  for (const edge of graph.edges) {
    lists[edge.from].push(edge.to);
    lists[edge.to].push(edge.from);
  }
  return lists;
}

/** The places within `depth` links of `center`, in either direction, nearest first. */
export function within(
  graph: ViewGraph,
  center: number,
  depth: number,
): number[] {
  const lists = neighbourLists(graph);
  const kept = [center];
  const seen = new Set(kept);
  let frontier = kept;
  for (let step = 0; step < depth; step++) {
    const next: number[] = [];
    for (const index of frontier) {
      for (const other of lists[index]) {
        if (!seen.has(other)) {
          seen.add(other);
          next.push(other);
        }
      }
    }
    kept.push(...next);
    frontier = next;
  }
  return kept;
}

/** The nodes at `places`, in that order, and the edges between them. Nodes keep
 *  their weight, so they keep their size. */
export function keepNodes(
  graph: ViewGraph,
  places: readonly number[],
): ViewGraph {
  const at = new Map(places.map((place, index) => [place, index]));
  const edges: ViewEdge[] = [];
  for (const edge of graph.edges) {
    const from = at.get(edge.from);
    const to = at.get(edge.to);
    if (from !== undefined && to !== undefined) {
      edges.push({ from, to, count: edge.count });
    }
  }
  return { nodes: places.map((place) => graph.nodes[place]), edges };
}

/**
 * The part of the graph within `depth` links of `center`, in either direction;
 * `center` comes first. Nodes weigh what they weigh in this part alone. Returns
 * null when the key is not in the graph.
 */
export function neighbourhood(
  graph: ViewGraph,
  centerKey: string,
  depth: number,
): ViewGraph | null {
  const center = graph.nodes.findIndex((node) => node.key === centerKey);
  if (center < 0) {
    return null;
  }
  const part = keepNodes(graph, within(graph, center, depth));
  const nodes = part.nodes.map((node) => ({ ...node, weight: 0 }));
  for (const edge of part.edges) {
    nodes[edge.from].weight += edge.count;
    nodes[edge.to].weight += edge.count;
  }
  return { nodes, edges: part.edges };
}

/** Counts by kind, for the page's header. */
export function countKinds(graph: NoteGraph): Record<NodeKind, number> {
  const counts: Record<NodeKind, number> = {
    note: 0,
    missing: 0,
    tag: 0,
    task: 0,
  };
  for (const node of graph.nodes) {
    counts[node.kind] += 1;
  }
  return counts;
}
