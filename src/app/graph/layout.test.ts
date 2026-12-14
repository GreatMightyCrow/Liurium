import { expect, test } from "vitest";
import { defaultSteps, runLayout } from "./layout";

// A chain 0-1-2 and a node 3 without links.
const request = () => ({
  radii: new Float32Array([5, 5, 5, 5]),
  links: new Uint32Array([0, 1, 1, 2]),
});

const distance = (positions: Float32Array, a: number, b: number) =>
  Math.hypot(
    positions[2 * a] - positions[2 * b],
    positions[2 * a + 1] - positions[2 * b + 1],
  );

test("every node gets a finite place, and linked nodes sit closer", () => {
  const positions = runLayout(request());

  expect(positions).toHaveLength(8);
  expect([...positions].every(Number.isFinite)).toBe(true);
  expect(distance(positions, 0, 1)).toBeLessThan(distance(positions, 0, 3));
});

test("the same graph gives the same picture", () => {
  expect([...runLayout(request())]).toEqual([...runLayout(request())]);
});

test("a pinned node stays at the middle", () => {
  const positions = runLayout({ ...request(), pinned: 1 });

  expect([positions[2], positions[3]]).toEqual([0, 0]);
});

test("known places are where the layout starts", () => {
  const start = new Float32Array([500, 500, NaN, NaN, NaN, NaN, NaN, NaN]);
  const moved = runLayout({ ...request(), start, steps: 1 });
  const fresh = runLayout({ ...request(), steps: 1 });

  expect(moved[0]).toBeGreaterThan(300);
  expect(fresh[0]).toBeLessThan(300);
});

test("links to nodes that do not exist are left out", () => {
  const positions = runLayout({
    radii: new Float32Array([5, 5]),
    links: new Uint32Array([0, 7, 1, 1, 0]),
  });

  expect([...positions].every(Number.isFinite)).toBe(true);
});

test("an empty graph has no places", () => {
  expect(
    runLayout({ radii: new Float32Array(), links: new Uint32Array() }),
  ).toHaveLength(0);
});

test("big graphs take fewer steps, so the largest project waits seconds", () => {
  expect(defaultSteps(10)).toBe(300);
  expect(defaultSteps(1000)).toBe(300);
  expect(defaultSteps(1750)).toBe(210);
  expect(defaultSteps(2500)).toBe(120);
  expect(defaultSteps(5000)).toBe(120);
});
