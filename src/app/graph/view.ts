import { type Quadtree, quadtree } from "d3-quadtree";
import type { ViewNode } from "./model";

/** Screen = layout × k + (x, y), in CSS pixels. */
export interface Camera {
  x: number;
  y: number;
  k: number;
}

export const MIN_ZOOM = 0.02;
export const MAX_ZOOM = 8;

/** A node's radius in layout units: notes grow with their links, others stay small. */
export function nodeRadius(node: Pick<ViewNode, "kind" | "weight">): number {
  switch (node.kind) {
    case "note":
      return Math.min(11, 3.5 + Math.sqrt(node.weight) * 1.3);
    case "tag":
      return 5;
    case "missing":
    case "task":
      return 4.5;
  }
}

export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

/** The box around all nodes, radii included; a unit box for an empty graph. */
export function bounds(positions: Float32Array, radii: Float32Array): Box {
  if (radii.length === 0) {
    return { x0: -1, y0: -1, x1: 1, y1: 1 };
  }
  const box = { x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity };
  for (let index = 0; index < radii.length; index++) {
    const x = positions[2 * index];
    const y = positions[2 * index + 1];
    const r = radii[index];
    box.x0 = Math.min(box.x0, x - r);
    box.y0 = Math.min(box.y0, y - r);
    box.x1 = Math.max(box.x1, x + r);
    box.y1 = Math.max(box.y1, y + r);
  }
  return box;
}

const clampZoom = (k: number) => Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, k));

/** The camera that shows the whole box in a width × height view, with padding. */
export function fitCamera(
  box: Box,
  width: number,
  height: number,
  padding: number,
  maxZoom = 2,
): Camera {
  const spanX = Math.max(box.x1 - box.x0, 1);
  const spanY = Math.max(box.y1 - box.y0, 1);
  const k = clampZoom(
    Math.min(
      (width - 2 * padding) / spanX,
      (height - 2 * padding) / spanY,
      maxZoom,
    ),
  );
  return {
    k,
    x: width / 2 - ((box.x0 + box.x1) / 2) * k,
    y: height / 2 - ((box.y0 + box.y1) / 2) * k,
  };
}

/** Zooms by `factor` keeping the layout point under (sx, sy) in place. */
export function zoomAt(
  camera: Camera,
  factor: number,
  sx: number,
  sy: number,
): Camera {
  const k = clampZoom(camera.k * factor);
  const scale = k / camera.k;
  return {
    k,
    x: sx - (sx - camera.x) * scale,
    y: sy - (sy - camera.y) * scale,
  };
}

/** Moves the camera so a layout point sits at the view's middle. */
export function centerOn(
  camera: Camera,
  px: number,
  py: number,
  width: number,
  height: number,
): Camera {
  return {
    k: camera.k,
    x: width / 2 - px * camera.k,
    y: height / 2 - py * camera.k,
  };
}

/** Whether a layout point is inside the view, with a margin in pixels. */
export function inView(
  camera: Camera,
  px: number,
  py: number,
  width: number,
  height: number,
  margin: number,
): boolean {
  const sx = px * camera.k + camera.x;
  const sy = py * camera.k + camera.y;
  return (
    sx >= margin &&
    sy >= margin &&
    sx <= width - margin &&
    sy <= height - margin
  );
}

/** Whether any node's middle is inside the view. */
export function anyInView(
  camera: Camera,
  positions: Float32Array,
  width: number,
  height: number,
): boolean {
  for (let at = 0; at + 1 < positions.length; at += 2) {
    if (inView(camera, positions[at], positions[at + 1], width, height, 0)) {
      return true;
    }
  }
  return false;
}

export type NodeTree = Quadtree<number>;

export function nodeTree(positions: Float32Array, count: number): NodeTree {
  const indexes = Array.from({ length: count }, (_, index) => index);
  return quadtree<number>()
    .x((index) => positions[2 * index])
    .y((index) => positions[2 * index + 1])
    .addAll(indexes);
}

/** The node under a screen point, or null. Small nodes still take a few pixels. */
export function hitNode(
  tree: NodeTree,
  positions: Float32Array,
  radii: Float32Array,
  camera: Camera,
  sx: number,
  sy: number,
): number | null {
  const px = (sx - camera.x) / camera.k;
  const py = (sy - camera.y) / camera.k;
  const reach = Math.max(11, 6 / camera.k);
  const found = tree.find(px, py, reach + 6 / camera.k);
  if (found === undefined) {
    return null;
  }
  const dx = positions[2 * found] - px;
  const dy = positions[2 * found + 1] - py;
  const grab = Math.max(radii[found], 6 / camera.k);
  return dx * dx + dy * dy <= grab * grab ? found : null;
}

/**
 * The order in which labels claim space: the selected node, its neighbours,
 * then the rest by weight. Ties keep the node order.
 */
export function labelOrder(
  weights: ArrayLike<number>,
  selected: number | null,
  neighbours: readonly number[],
): number[] {
  const first = selected === null ? [] : [selected];
  const near = new Set(neighbours);
  const rest = Array.from({ length: weights.length }, (_, index) => index)
    .filter((index) => index !== selected)
    .sort((a, b) => {
      const nearA = near.has(a) ? 1 : 0;
      const nearB = near.has(b) ? 1 : 0;
      return nearB - nearA || weights[b] - weights[a] || a - b;
    });
  return [...first, ...rest];
}

export interface LabelSpot {
  index: number;
  /** Middle of the text's top edge, in screen pixels. */
  x: number;
  y: number;
}

/**
 * Chooses the labels to draw: in `order`, each label below its node is kept
 * when it fits in the view and does not overlap a kept label. Stops after
 * `limit` labels so a huge graph stays quick.
 */
export function placeLabels(
  order: readonly number[],
  positions: Float32Array,
  radii: Float32Array,
  camera: Camera,
  width: number,
  height: number,
  textWidth: (index: number) => number,
  lineHeight: number,
  limit: number,
): LabelSpot[] {
  const cell = 64;
  const grid = new Map<number, Box[]>();
  const key = (cx: number, cy: number) => cy * 100_003 + cx;
  const kept: LabelSpot[] = [];
  for (const index of order) {
    if (kept.length >= limit) break;
    const x = positions[2 * index] * camera.k + camera.x;
    const y =
      (positions[2 * index + 1] + radii[index]) * camera.k + camera.y + 3;
    const half = textWidth(index) / 2;
    const box = {
      x0: x - half - 2,
      y0: y,
      x1: x + half + 2,
      y1: y + lineHeight,
    };
    if (box.x0 < 0 || box.y0 < 0 || box.x1 > width || box.y1 > height) {
      continue;
    }
    const cells: number[] = [];
    for (
      let cx = Math.floor(box.x0 / cell);
      cx <= Math.floor(box.x1 / cell);
      cx++
    ) {
      for (
        let cy = Math.floor(box.y0 / cell);
        cy <= Math.floor(box.y1 / cell);
        cy++
      ) {
        cells.push(key(cx, cy));
      }
    }
    const overlaps = cells.some((at) =>
      (grid.get(at) ?? []).some(
        (other) =>
          box.x0 < other.x1 &&
          other.x0 < box.x1 &&
          box.y0 < other.y1 &&
          other.y0 < box.y1,
      ),
    );
    if (overlaps) continue;
    for (const at of cells) {
      const list = grid.get(at);
      if (list === undefined) grid.set(at, [box]);
      else list.push(box);
    }
    kept.push({ index, x, y });
  }
  return kept;
}

export type Direction = "left" | "right" | "up" | "down";

const unit: Record<Direction, [number, number]> = {
  left: [-1, 0],
  right: [1, 0],
  up: [0, -1],
  down: [0, 1],
};

/**
 * The node to move to with an arrow key: among `preferred` (the linked nodes)
 * the one best in that direction, else among all nodes. Within 60° of the
 * direction; closer to the direction and nearer wins. Null when none.
 */
export function step(
  positions: Float32Array,
  count: number,
  from: number,
  preferred: readonly number[],
  direction: Direction,
): number | null {
  const [ux, uy] = unit[direction];
  const best = (candidates: Iterable<number>): number | null => {
    let found: number | null = null;
    let score = Infinity;
    for (const index of candidates) {
      if (index === from) continue;
      const dx = positions[2 * index] - positions[2 * from];
      const dy = positions[2 * index + 1] - positions[2 * from + 1];
      const distance = Math.hypot(dx, dy);
      if (distance === 0) continue;
      const along = (dx * ux + dy * uy) / distance;
      if (along < 0.5) continue;
      const value = distance * (2 - along);
      if (value < score) {
        score = value;
        found = index;
      }
    }
    return found;
  };
  return (
    best(preferred) ?? best(Array.from({ length: count }, (_, index) => index))
  );
}
