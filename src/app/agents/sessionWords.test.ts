import { expect, test } from "vitest";
import type { SessionEntry, SessionInfo } from "../../lib/ipc/commands";
import {
  type Looked,
  lookTarget,
  lookWords,
  runningTime,
  sessionItems,
} from "./sessionWords";

const looked = (target: string, more: Partial<Looked> = {}): Looked => ({
  what: "looked",
  look: "read",
  target,
  outcome: "done",
  ...more,
});

test("a look says what was done, what failed and what was refused", () => {
  expect(lookWords(looked("a.md"))).toBe("Read");
  expect(lookWords(looked("a.md", { outcome: "failed" }))).toBe(
    "Could not read",
  );
  expect(lookWords(looked("x", { look: "search", outcome: "failed" }))).toBe(
    "Could not search for",
  );
  expect(lookWords(looked(".env", { outcome: "refused" }))).toBe("Refused");
});

test("a list of the top names the project's folder, a search keeps its text", () => {
  for (const top of ["", ".", "./", "/"]) {
    expect(lookTarget(looked(top, { look: "list" }))).toBe(
      "the project’s folder",
    );
  }
  expect(lookTarget(looked("src", { look: "list" }))).toBe("src");
  expect(lookTarget(looked(".", { look: "search" }))).toBe(".");
});

test("the running time counts whole minutes and stops at the end", () => {
  const info = (sinceMs: number, endedMs: number | null): SessionInfo => ({
    id: 1,
    title: "",
    phase: "running",
    level: "readOnly",
    sinceMs,
    endedMs,
  });
  const minutes = (n: number) => new Date(n * 60000);
  expect(runningTime(info(0, null), new Date(59999))).toBe("Under 1 min");
  expect(runningTime(info(0, null), minutes(6))).toBe("6 min");
  expect(runningTime(info(0, null), minutes(125))).toBe("2 h 5 min");
  expect(runningTime(info(0, 3 * 60000), minutes(50))).toBe("3 min");
});

test("looks in a row stand together, and keys stay when old entries go", () => {
  const entries: SessionEntry[] = [
    { what: "you", text: "Look" },
    looked("a"),
    looked("b"),
    { what: "agent", text: "Done", cut: false },
    looked("c"),
  ];
  const items = sessionItems(entries, 10);
  expect(items.map(({ kind, key }) => [kind, key])).toEqual([
    ["entry", 10],
    ["looks", 11],
    ["entry", 13],
    ["looks", 14],
  ]);
  expect(items[1]).toMatchObject({ looks: [looked("a"), looked("b")] });
  expect(sessionItems(entries.slice(3), 13).map(({ key }) => key)).toEqual([
    13, 14,
  ]);
});
