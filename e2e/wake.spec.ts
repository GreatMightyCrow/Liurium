import { writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./app";

// M5-020: a mention in the chat wakes a Claude Code session outside Liurium through its
// wake hook. The hook is the real `liurium.exe --wake-hook`, given what Claude Code gives
// a Stop hook; only the agent's program around it is a stand-in.

const goTo = (page: Page, name: string) =>
  page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name })
    .click();

const claudeCode = {
  protocolVersion: "2025-06-18",
  capabilities: {},
  clientInfo: { name: "claude-code", title: "Claude Code", version: "2.1.348" },
};

test("a mention by the user wakes the hook of a connected Claude Code, only while switched on", async ({
  app,
}) => {
  const garden = app.folder("Garden-");
  writeFileSync(join(garden, "Plan.md"), "# Plan\n");
  const page = await app.launch({ pick: garden });
  await goTo(page, "Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
  await goTo(page, "Agents");
  await page.getByRole("switch", { name: /^Agents may work with/ }).click();

  const agent = app.agent(garden);
  await agent.ask("initialize", claudeCode);
  const here = page.getByRole("region", { name: "Here now" });
  await expect(here.getByText("Claude Code", { exact: true })).toBeVisible();

  // Switched off, as for every project: a mention wakes nobody.
  const waking = page.getByRole("switch", { name: "Mentions wake agents" });
  await expect(waking).not.toBeChecked();
  const asleep = app.wakeHook(garden, "session-1");
  const field = page.getByRole("textbox", { name: "Write to everyone" });
  await field.fill("@Claude Code are you there?");
  await field.press("Enter");
  await expect(page.getByRole("log").getByText("are you there?")).toBeVisible();
  // The hook would have ended at once; give it a moment to show it does not.
  await page.waitForTimeout(1000);
  expect(asleep.running()).toBe(true);

  await waking.click();
  await expect(waking).toBeChecked();
  // A newer hook of the same session takes the older one's place.
  const hook = app.wakeHook(garden, "session-1");
  expect((await asleep.ended).code).toBe(0);
  await expect(here.getByText("Wakes when mentioned")).toBeVisible();

  // Chosen from the suggestions, as the user does.
  await field.pressSequentially("@cl");
  await page
    .getByRole("listbox", { name: "Agents to mention" })
    .getByRole("option", { name: "Claude Code" })
    .waitFor();
  await field.press("Enter");
  await field.pressSequentially("please read the plan");
  await expect(field).toHaveValue("@Claude Code please read the plan");
  await field.press("Enter");

  const { code, said } = await hook.ended;
  expect(code).toBe(2);
  expect(said).toContain("the user mentioned you in the chat room");
  // Only Liurium's own words, never the post.
  expect(said).not.toContain("please read the plan");
  await expect(here.getByText("Wakes when mentioned")).toHaveCount(0);

  const posts = JSON.parse(await agent.tool("read_posts")) as {
    posts: { text: string; mentionsYou: boolean }[];
  };
  expect(
    posts.posts.map(({ text, mentionsYou }) => [text, mentionsYou]),
  ).toEqual([
    ["@Claude Code are you there?", true],
    ["@Claude Code please read the plan", true],
  ]);
  await agent.leave();
});
