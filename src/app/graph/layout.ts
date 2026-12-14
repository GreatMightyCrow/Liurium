import {
  forceCollide,
  forceLink,
  forceManyBody,
  forceSimulation,
  forceX,
  forceY,
  type SimulationNodeDatum,
} from "d3-force";

/** What the layout needs, as plain arrays so it can cross to a worker. */
export interface LayoutRequest {
  /** Each node's radius in layout units; the length is the node count. */
  radii: Float32Array;
  /** Edge ends as pairs: from, to, from, to … */
  links: Uint32Array;
  /** Start positions as pairs; NaN where a node has none yet. Optional. */
  start?: Float32Array;
  /** A node held at the middle (the open note in the local graph). */
  pinned?: number;
  /** Simulation steps; by default fewer for big graphs (`defaultSteps`). */
  steps?: number;
}

interface LayoutNode extends SimulationNodeDatum {
  index: number;
}

/**
 * Lays the graph out with d3-force (ADR-0023) and returns the positions as
 * pairs. Runs to the end at once: there is no animated layout, which also
 * keeps reduced motion. d3-force starts from a fixed pattern and uses its own
 * seeded random numbers, so the same request gives the same picture.
 */
export function runLayout(request: LayoutRequest): Float32Array {
  const { radii, links, start, pinned } = request;
  const count = radii.length;
  const steps = Math.max(1, request.steps ?? defaultSteps(count));
  const nodes: LayoutNode[] = [];
  for (let index = 0; index < count; index++) {
    const node: LayoutNode = { index };
    const x = start?.[2 * index];
    const y = start?.[2 * index + 1];
    if (x !== undefined && y !== undefined && !isNaN(x) && !isNaN(y)) {
      node.x = x;
      node.y = y;
    }
    nodes.push(node);
  }
  if (pinned !== undefined && pinned < count) {
    nodes[pinned].fx = 0;
    nodes[pinned].fy = 0;
  }
  const edges: { source: number; target: number }[] = [];
  for (let at = 0; at + 1 < links.length; at += 2) {
    const source = links[at];
    const target = links[at + 1];
    if (source < count && target < count && source !== target) {
      edges.push({ source, target });
    }
  }
  const simulation = forceSimulation(nodes)
    .force(
      "link",
      forceLink<LayoutNode, { source: number; target: number }>(edges)
        .distance(42)
        .strength(0.5),
    )
    .force("charge", forceManyBody().strength(-110))
    .force("x", forceX(0).strength(0.06))
    .force("y", forceY(0).strength(0.08))
    .force(
      "collide",
      forceCollide<LayoutNode>((node) => radii[node.index] + 6),
    )
    // Cools down within the steps, as d3's default does within 300.
    .alphaDecay(1 - Math.pow(0.001, 1 / steps))
    .stop();
  simulation.tick(steps);
  const positions = new Float32Array(2 * count);
  nodes.forEach((node, index) => {
    positions[2 * index] = node.x ?? 0;
    positions[2 * index + 1] = node.y ?? 0;
  });
  return positions;
}

/**
 * Steps for a graph of `count` nodes: d3's 300 up to 1000 nodes, then fewer,
 * down to 120 from 2500 nodes. A step costs about the same per node, so a
 * project at Rust's limit (5000 nodes, 20 000 links) waits seconds, not ten.
 */
export function defaultSteps(count: number): number {
  if (count <= 1000) return 300;
  return Math.max(120, Math.round(300 - ((count - 1000) / 1500) * 180));
}
