import { expect, test } from "vitest";
import { agentMark } from "./words";

test("an agent's tile has two letters and a tone of its own", () => {
  expect(agentMark("Claude Code")).toEqual({ letters: "CC", tone: "blue" });
  expect(agentMark("Codex")).toEqual({ letters: "CX", tone: "violet" });
  // A second one of the same program.
  expect(agentMark("Claude Code 2")).toEqual({ letters: "C2", tone: "cyan" });
  expect(agentMark("Codex 2")).toEqual({ letters: "C2", tone: "plain" });
  expect(agentMark("Gemini CLI").letters).toBe("GC");
});

test("any name an agent may give itself makes a tile", () => {
  for (const name of [
    "",
    " ",
    "_",
    "x",
    "7",
    "Agent 1",
    "A 99999999999",
    "😀",
  ]) {
    const { letters, tone } = agentMark(name);
    expect(letters.length, name).toBeGreaterThan(0);
    expect(letters.length, name).toBeLessThanOrEqual(3);
    expect(tone, name).toBeDefined();
  }
});
