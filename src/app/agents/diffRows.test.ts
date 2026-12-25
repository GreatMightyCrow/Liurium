import { expect, test } from "vitest";
import type { SessionHunk } from "../../lib/ipc/commands";
import { changeSize, diffRows, sizeWords } from "./diffRows";

const hunk: SessionHunk = {
  oldStart: 44,
  newStart: 45,
  lines: [
    { kind: "same", text: "fn refresh() {" },
    { kind: "removed", text: "  let old = read();" },
    { kind: "added", text: "  let _held = lock();" },
    { kind: "added", text: "  let old = read();" },
    { kind: "same", text: "}" },
  ],
};

test("a changed line stands beside what replaces it, with each side's number", () => {
  expect(diffRows(hunk)).toEqual([
    {
      old: { number: 44, text: "fn refresh() {", kind: "same" },
      new: { number: 45, text: "fn refresh() {", kind: "same" },
    },
    {
      old: { number: 45, text: "  let old = read();", kind: "removed" },
      new: { number: 46, text: "  let _held = lock();", kind: "added" },
    },
    {
      old: null,
      new: { number: 47, text: "  let old = read();", kind: "added" },
    },
    {
      old: { number: 46, text: "}", kind: "same" },
      new: { number: 48, text: "}", kind: "same" },
    },
  ]);
});

test("lines only removed at the end keep an empty new side", () => {
  const rows = diffRows({
    oldStart: 1,
    newStart: 1,
    lines: [
      { kind: "same", text: "a" },
      { kind: "removed", text: "b" },
      { kind: "removed", text: "c" },
    ],
  });
  expect(rows.map(({ old, new: next }) => [old?.number, next?.number])).toEqual(
    [
      [1, 1],
      [2, undefined],
      [3, undefined],
    ],
  );
});

test("the size of a change in words", () => {
  expect(sizeWords(changeSize([hunk, hunk]), false)).toBe(
    "2 places: 4 lines added, 2 removed",
  );
  expect(sizeWords({ places: 1, added: 0, removed: 1 }, false)).toBe(
    "1 place: 1 line removed",
  );
  expect(sizeWords({ places: 1, added: 1, removed: 0 }, false)).toBe(
    "1 place: 1 line added",
  );
  expect(sizeWords({ places: 1, added: 6, removed: 0 }, true)).toBe(
    "new file, 6 lines",
  );
  expect(sizeWords({ places: 0, added: 0, removed: 0 }, true)).toBe(
    "new empty file",
  );
});
