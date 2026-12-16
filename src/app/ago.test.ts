import { expect, test } from "vitest";
import { ago } from "./ago";

test.each([
  [0, "this minute"],
  [5, "5 minutes ago"],
  [59, "59 minutes ago"],
  [60, "1 hour ago"],
  [60 * 23, "23 hours ago"],
  [60 * 24, "yesterday"],
  [60 * 24 * 3, "3 days ago"],
])("%i minutes back reads “%s”", (minutes, text) => {
  const now = new Date("2026-12-16T12:00:00Z");
  expect(ago(new Date(now.getTime() - minutes * 60000), now)).toBe(text);
});
