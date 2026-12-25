import { expect, test } from "vitest";
import { visiblePieces } from "./visibleText";

test("plain text stays one piece, a tab included", () => {
  expect(visiblePieces("\tlet a = 1;")).toEqual([{ text: "\tlet a = 1;" }]);
  expect(visiblePieces("")).toEqual([{ text: "" }]);
});

test("a character that turns the reading direction is named, not applied", () => {
  // Trojan Source: the comment would look as if it ended earlier.
  expect(visiblePieces("/* admin\u202E \u2066*/ x")).toEqual([
    { text: "/* admin" },
    { code: "U+202E" },
    { text: " " },
    { code: "U+2066" },
    { text: "*/ x" },
  ]);
});

test("characters that show nothing or break lines are named too", () => {
  expect(visiblePieces("a\u200Bb\u0000\u001B[31m\u2028\uFEFF\u0085")).toEqual([
    { text: "a" },
    { code: "U+200B" },
    { text: "b" },
    { code: "U+0000" },
    { code: "U+001B" },
    { text: "[31m" },
    { code: "U+2028" },
    { code: "U+FEFF" },
    { code: "U+0085" },
  ]);
});

test("letters of other scripts and emoji stay as they are", () => {
  expect(visiblePieces("café שלום 名前 🙂")).toEqual([
    { text: "café שלום 名前 🙂" },
  ]);
});
