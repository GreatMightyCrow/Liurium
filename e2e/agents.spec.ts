import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./app";

const goTo = (page: Page, name: string) =>
  page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name })
    .click();

const initialize = {
  protocolVersion: "2025-06-18",
  capabilities: {},
  clientInfo: { name: "test-agent", title: "Test Agent", version: "1.2.3" },
};

test("an agent's program reads the project through the helper, only while the user allows it", async ({
  app,
}) => {
  const garden = app.folder("Garden-");
  mkdirSync(join(garden, "Ideas"));
  writeFileSync(join(garden, "Ideas", "Beds.md"), "Tomatoes by the wall.\n");
  const page = await app.launch({ pick: garden });
  await goTo(page, "Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();

  // Connected, but the switch is off, as for every new project.
  const agent = app.agent(join(garden, "Ideas"));
  const hello = await agent.ask("initialize", initialize);
  expect(hello.result?.protocolVersion).toBe("2025-06-18");
  expect(await agent.tool("list_notes")).toContain("switched off");

  await goTo(page, "Agents");
  const control = page.getByRole("switch", { name: /^Let agents work with/ });
  await expect(control).not.toBeChecked();
  await control.click();
  await expect(control).toBeChecked();
  const connected = page.getByRole("region", { name: "Connected now" });
  await expect(connected.getByText("Test Agent")).toBeVisible();

  const tools = (await agent.ask("tools/list")).result?.tools ?? [];
  expect(tools.map((tool) => tool.name)).toContain("read_note");
  expect(await agent.tool("read_note", { path: "Ideas/Beds.md" })).toContain(
    "Tomatoes by the wall.",
  );
  // The page follows without being asked.
  await expect(connected.getByText(/^Read a note, /)).toBeVisible();

  // The line to paste names this very program.
  await page
    .getByRole("button", { name: "Copy for Claude Code in VS Code" })
    .click();
  await expect(page.getByText("Copied.")).toBeVisible();

  const stranger = app.agent(app.folder("Elsewhere-"));
  await stranger.ask("initialize", initialize);
  expect(await stranger.tool("list_notes")).toContain("another project open");
  await expect(connected.getByText("Test Agent")).toHaveCount(1);
  await stranger.leave();

  await control.click();
  await expect(control).not.toBeChecked();
  expect(await agent.tool("list_notes")).toContain("switched off");

  await control.click();
  await expect(connected.getByText("Test Agent")).toBeVisible();
  await agent.leave();
  await expect(connected.getByText(/No agent is connected/)).toBeVisible();
});

test("an agent is told that Liurium is closed, and goes on after a restart", async ({
  app,
}) => {
  const garden = app.folder("Garden-");
  writeFileSync(join(garden, "Plan.md"), "# Plan\n");
  let page = await app.launch({ pick: garden });
  await goTo(page, "Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
  await goTo(page, "Agents");
  const control = () =>
    page.getByRole("switch", { name: /^Let agents work with/ });
  await control().click();
  await expect(control()).toBeChecked();

  const agent = app.agent(garden);
  await agent.ask("initialize", initialize);
  expect(await agent.tool("list_notes")).toContain("Plan.md");
  await app.stop();
  // The first call may meet the connection while it ends.
  await expect
    .poll(() => agent.tool("list_notes"))
    .toContain("Liurium is not running");

  page = await app.launch();
  await goTo(page, "Agents");
  await expect(control()).toBeChecked();
  await expect.poll(() => agent.tool("list_notes")).toContain("Plan.md");
  await agent.leave();
});
