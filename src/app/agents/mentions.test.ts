import { expect, test } from "vitest";
import { mention, suggestions, typingAt } from "./mentions";

const HERE = ["Claude Code", "Codex", "Codex 2"];

test("what is typed after an @ is found up to the caret", () => {
  expect(typingAt("@", 1)).toEqual({ start: 0, typed: "" });
  expect(typingAt("Look, @Cla", 10)).toEqual({ start: 6, typed: "Cla" });
  expect(typingAt("(@Claude C", 10)).toEqual({ start: 1, typed: "Claude C" });
  // Only up to the caret.
  expect(typingAt("@Codex and more", 3)).toEqual({ start: 0, typed: "Co" });
});

test("an address, a new line or no @ is no mention", () => {
  expect(typingAt("mail@Co", 7)).toBeNull();
  expect(typingAt("@Codex\nnext", 11)).toBeNull();
  expect(typingAt("Codex", 5)).toBeNull();
  expect(typingAt(`@${"x".repeat(61)}`, 62)).toBeNull();
});

test("names are suggested by their beginning, case aside", () => {
  expect(suggestions(HERE, "")).toEqual(HERE);
  expect(suggestions(HERE, "co")).toEqual(["Codex", "Codex 2"]);
  expect(suggestions(HERE, "claude c")).toEqual(["Claude Code"]);
  expect(suggestions(HERE, "Codex 2 ")).toEqual([]);
});

test("a chosen name takes the place of what was typed", () => {
  const text = "Please @cl look";
  const typing = typingAt(text, 10);
  expect(typing).not.toBeNull();
  if (typing === null) {
    return;
  }
  expect(mention(text, 10, typing, "Claude Code")).toEqual({
    text: "Please @Claude Code look",
    caret: 19,
  });
  expect(mention("@co", 3, { start: 0, typed: "co" }, "Codex")).toEqual({
    text: "@Codex ",
    caret: 7,
  });
});
