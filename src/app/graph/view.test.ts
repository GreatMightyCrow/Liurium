import { expect, test } from "vitest";
import {
  anyInView,
  bounds,
  centerOn,
  fitCamera,
  hitNode,
  inView,
  labelOrder,
  MAX_ZOOM,
  nodeRadius,
  nodeTree,
  placeLabels,
  step,
  zoomAt,
} from "./view";

test("notes grow with their links up to a limit; other kinds stay small", () => {
  expect(nodeRadius({ kind: "note", weight: 0 })).toBe(3.5);
  expect(nodeRadius({ kind: "note", weight: 4 })).toBeCloseTo(6.1);
  expect(nodeRadius({ kind: "note", weight: 10_000 })).toBe(11);
  expect(nodeRadius({ kind: "tag", weight: 50 })).toBe(5);
  expect(nodeRadius({ kind: "task", weight: 50 })).toBe(4.5);
  expect(nodeRadius({ kind: "missing", weight: 50 })).toBe(4.5);
});

test("the fitted camera shows the whole graph in the middle of the view", () => {
  const positions = new Float32Array([-100, 0, 100, 50]);
  const radii = new Float32Array([10, 10]);
  const box = bounds(positions, radii);
  expect(box).toEqual({ x0: -110, y0: -10, x1: 110, y1: 60 });

  const camera = fitCamera(box, 640, 480, 20, 4);
  expect(camera.k).toBeCloseTo(600 / 220);
  // The box's middle lands in the view's middle.
  expect(0 * camera.k + camera.x).toBeCloseTo(320);
  expect(25 * camera.k + camera.y).toBeCloseTo(240);
  // A single node is not blown up past the limit.
  expect(
    fitCamera(
      bounds(new Float32Array([0, 0]), new Float32Array([4])),
      640,
      480,
      20,
    ).k,
  ).toBe(2);
  expect(bounds(new Float32Array(), new Float32Array())).toEqual({
    x0: -1,
    y0: -1,
    x1: 1,
    y1: 1,
  });
});

test("zooming keeps the point under the pointer in place, within limits", () => {
  const camera = { x: 10, y: 20, k: 1 };
  const zoomed = zoomAt(camera, 2, 110, 70);

  expect(zoomed.k).toBe(2);
  // Layout point (100, 50) was at (110, 70) and still is.
  expect(100 * zoomed.k + zoomed.x).toBe(110);
  expect(50 * zoomed.k + zoomed.y).toBe(70);
  expect(zoomAt(camera, 1000, 0, 0).k).toBe(MAX_ZOOM);
});

test("centering puts the point in the middle; the view test sees it", () => {
  const camera = centerOn({ x: 0, y: 0, k: 2 }, 50, 50, 400, 300);

  expect(camera).toEqual({ x: 100, y: 50, k: 2 });
  expect(inView(camera, 50, 50, 400, 300, 24)).toBe(true);
  expect(inView(camera, 500, 50, 400, 300, 24)).toBe(false);
});

test("a view that shows no node at all is told apart from one that shows some", () => {
  const camera = { x: 0, y: 0, k: 1 };
  const far = new Float32Array([-50, 10, 900, 900]);

  expect(anyInView(camera, far, 800, 600)).toBe(false);
  expect(
    anyInView(camera, new Float32Array([...far, 400, 300]), 800, 600),
  ).toBe(true);
});

test("the node under the pointer is found, and empty space finds none", () => {
  const positions = new Float32Array([0, 0, 100, 0]);
  const radii = new Float32Array([5, 5]);
  const tree = nodeTree(positions, 2);
  const camera = { x: 10, y: 10, k: 1 };

  expect(hitNode(tree, positions, radii, camera, 13, 12)).toBe(0);
  expect(hitNode(tree, positions, radii, camera, 108, 10)).toBe(1);
  expect(hitNode(tree, positions, radii, camera, 60, 10)).toBeNull();
  // Zoomed far out, a tiny node still takes a few pixels.
  const far = { x: 0, y: 0, k: 0.05 };
  expect(hitNode(tree, positions, radii, far, 5, 0)).toBe(1);
});

test("labels are ranked: selected, its neighbours, then by weight", () => {
  expect(labelOrder([1, 9, 3, 9, 0], 4, [0, 2])).toEqual([4, 2, 0, 1, 3]);
  expect(labelOrder([1, 9, 3], null, [])).toEqual([1, 2, 0]);
});

test("a label that would overlap one placed before it, or leave the view, is left out", () => {
  // Nodes 0 and 1 almost on top of each other, node 2 apart, node 3 off screen.
  const positions = new Float32Array([100, 100, 104, 102, 300, 100, 900, 100]);
  const radii = new Float32Array([5, 5, 5, 5]);
  const camera = { x: 0, y: 0, k: 1 };
  const spots = placeLabels(
    [1, 0, 2, 3],
    positions,
    radii,
    camera,
    400,
    300,
    () => 60,
    16,
    10,
  );

  expect(spots.map((spot) => spot.index)).toEqual([1, 2]);
  expect(spots[0]).toEqual({ index: 1, x: 104, y: 110 });
  expect(
    placeLabels([0, 2], positions, radii, camera, 400, 300, () => 60, 16, 1),
  ).toHaveLength(1);
});

test("arrow keys go to the linked node in that direction, else to any node there", () => {
  // 0 in the middle; 1 right, 2 up (both linked); 3 left, not linked.
  const positions = new Float32Array([0, 0, 50, 5, 0, -40, -30, 0]);

  expect(step(positions, 4, 0, [1, 2], "right")).toBe(1);
  expect(step(positions, 4, 0, [1, 2], "up")).toBe(2);
  expect(step(positions, 4, 0, [1, 2], "left")).toBe(3);
  expect(step(positions, 4, 0, [1, 2], "down")).toBeNull();
});
