import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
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
  const control = page.getByRole("switch", { name: /^Agents may work with/ });
  await expect(control).not.toBeChecked();
  await control.click();
  await expect(control).toBeChecked();
  const connected = page.getByRole("region", { name: "Here now" });
  await expect(connected.getByText("Test Agent")).toBeVisible();

  const tools = (await agent.ask("tools/list")).result?.tools ?? [];
  expect(tools.map((tool) => tool.name)).toContain("read_note");
  expect(await agent.tool("read_note", { path: "Ideas/Beds.md" })).toContain(
    "Tomatoes by the wall.",
  );
  // The page follows without being asked.
  await expect(connected.getByText("Read a note")).toBeVisible();

  // The line to paste names this very program.
  await page.getByRole("button", { name: "Connect an agent" }).click();
  const dialog = page.getByRole("dialog", { name: "Connect an agent" });
  await dialog
    .getByRole("button", { name: "Copy for Claude Code in VS Code" })
    .click();
  await expect(dialog.getByText("Copied.")).toBeVisible();
  await dialog.getByRole("button", { name: "Close" }).click();
  await expect(dialog).toHaveCount(0);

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
    page.getByRole("switch", { name: /^Agents may work with/ });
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

test("an agent writes notes, the open note follows, and the user takes a change back", async ({
  app,
}) => {
  const garden = app.folder("Garden-");
  const file = (name: string) => join(garden, name);
  writeFileSync(file("Plan.md"), "Tomatoes by the wall.\n");
  const page = await app.launch({ pick: garden });
  await goTo(page, "Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
  await goTo(page, "Agents");
  const control = page.getByRole("switch", { name: /^Agents may work with/ });
  await control.click();
  await expect(control).toBeChecked();
  const agent = app.agent(garden);
  await agent.ask("initialize", initialize);
  const version = async (path: string) => {
    const note = JSON.parse(await agent.tool("read_note", { path })) as {
      version: string;
    };
    return note.version;
  };

  await goTo(page, "Notes");
  const tree = page.getByRole("navigation", { name: "Notes in this project" });
  await tree.getByRole("link", { name: "Plan.md" }).click();
  const editor = page.locator(".cm-content");
  await expect(editor).toContainText("Tomatoes by the wall.");

  // The open note shows what the agent wrote, and so does the tree.
  await agent.tool("change_note", {
    path: "Plan.md",
    version: await version("Plan.md"),
    replace: [{ old: "Tomatoes", new: "Beans" }],
  });
  await expect(editor).toContainText("Beans by the wall.");
  await agent.tool("create_note", { path: "Frost.md", text: "Cover them." });
  await expect(tree.getByRole("link", { name: "Frost.md" })).toBeVisible();

  // It follows the open note to another name, and puts one in the trash.
  await agent.tool("move_note", { path: "Plan.md", to: "Garden.md" });
  await expect(
    page.getByRole("heading", { level: 2, name: "Garden.md", exact: true }),
  ).toBeVisible();
  await expect(editor).toContainText("Beans by the wall.");
  await agent.tool("trash_note", {
    path: "Frost.md",
    version: await version("Frost.md"),
  });
  await expect(tree.getByRole("link", { name: "Frost.md" })).toHaveCount(0);
  expect(existsSync(file("Frost.md"))).toBe(false);

  // All of it stands in the chat; the trashed note comes back from there.
  await goTo(page, "Agents");
  const chat = page.getByRole("log", { name: "Chat" });
  await expect(chat).toContainText("Test Agent moved the note Plan.md");
  await chat.getByRole("button", { name: "Restore Frost.md" }).click();
  const dialog = page.getByRole("dialog", { name: "Restore “Frost.md”?" });
  await dialog.getByRole("button", { name: "Restore note" }).click();
  await expect(page.getByText("Note restored")).toBeVisible();
  await expect(dialog).toHaveCount(0);
  expect(readFileSync(file("Frost.md"), "utf8")).toBe("Cover them.");

  // Agents are not offered that.
  expect(await agent.tool("restore_note", { change: 1 })).toContain(
    "no such tool",
  );
  await agent.leave();
});

test("two agents hand a task and a review to each other while the user watches and writes", async ({
  app,
}) => {
  const garden = app.folder("Garden-");
  const page = await app.launch({ pick: garden });
  await goTo(page, "Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
  await goTo(page, "Agents");
  const control = page.getByRole("switch", { name: /^Agents may work with/ });
  await control.click();
  // Until Rust has it, an agent is still told that it is switched off.
  await expect(control).toBeChecked();

  const enter = async (title: string) => {
    const agent = app.agent(garden);
    await agent.ask("initialize", {
      ...initialize,
      clientInfo: { name: title, title, version: "1" },
    });
    return agent;
  };
  const one = await enter("Agent One");
  const two = await enter("Agent Two");
  const read = (text: string) => JSON.parse(text) as Record<string, unknown>;

  const task = read(await one.tool("create_task", { title: "Rate limiter" }));
  const { id } = task;
  await one.tool("take_task", { id });
  await one.tool("set_activity", { text: "Looking at the lock" });
  expect(await two.tool("take_task", { id })).toContain("taken by Agent One");
  const connected = page.getByRole("region", { name: "Here now" });
  await expect(
    connected.getByRole("button", { name: "Rate limiter" }),
  ).toBeVisible();
  await expect(connected.getByText("Looking at the lock")).toBeVisible();

  await one.tool("write_post", {
    kind: "handover",
    task: id,
    text: "It is in, please review.",
  });
  await one.tool("give_back_task");
  expect(await two.tool("wait_for_news", { after: 0 })).toContain(
    "It is in, please review.",
  );
  await two.tool("take_task", { id });
  await two.tool("write_post", {
    kind: "review",
    task: id,
    text: "The lock is held too long.",
  });

  const question = read(
    await two.tool("write_post", { text: "Which limit do we want?" }),
  );

  // The chat has what is for everyone, and one place that leads to the task's thread.
  const chat = page.getByRole("log", { name: "Chat" });
  await expect(
    chat.getByRole("article").filter({ hasText: "Which limit" }),
  ).toContainText("Agent Two");
  await expect(chat.getByText("It is in, please review.")).toHaveCount(0);
  const card = chat.getByRole("button", { name: /^Rate limiter/ });
  await expect(card).toContainText("2 posts");
  await card.click();

  // All of it shows without being asked for, each under its writer's name.
  const thread = page.getByRole("region", { name: "Rate limiter" });
  const posts = thread.getByRole("log", { name: "Thread" });
  await expect(chat).toHaveCount(0);
  await expect(
    posts.getByRole("article").filter({ hasText: "It is in" }),
  ).toContainText("Agent One");
  await expect(
    posts.getByRole("article").filter({ hasText: "held too long" }),
  ).toContainText("Agent Two");
  await expect(posts).toContainText("Agent Two took this task");

  // A waiting agent hears the user at once, and knows that it is the user.
  const waiting = one.tool("wait_for_news", { after: question.id });
  const field = thread.getByRole("textbox", { name: "Write in this thread" });
  await field.fill("Fix that first.");
  await field.press("Enter");
  const heard = read(await waiting) as {
    posts: { text: string; byUser: boolean }[];
  };
  expect(heard.posts).toHaveLength(1);
  expect(heard.posts[0]).toMatchObject({
    text: "Fix that first.",
    byUser: true,
    task: { id },
  });
  await expect(field).toHaveValue("");

  await thread.getByRole("button", { name: "Back to chat" }).click();
  await expect(card).toBeFocused();
  await expect(card).toContainText("3 posts");

  // The task opens from its thread, has it too, and follows what an agent changes.
  await connected.getByRole("button", { name: "Rate limiter" }).click();
  await thread.getByRole("button", { name: "Open task" }).click();
  const title = page.getByRole("textbox", { name: "Title" });
  await expect(title).toHaveValue("Rate limiter");
  await expect(
    page
      .getByRole("region", { name: "Thread" })
      .getByText("The lock is held too long."),
  ).toBeVisible();
  const { version } = read(await two.tool("read_task", { id })).task as {
    version: number;
  };
  await two.tool("change_task", { id, version, title: "Rate limiter, fixed" });
  await expect(title).toHaveValue("Rate limiter, fixed");

  await two.tool("trash_task", { id });
  await expect(title).toHaveCount(0);
  expect(await two.tool("delete_task", { id })).toContain("no such tool");
  await expect(page.getByRole("button", { name: "Trash (1)" })).toBeVisible();
  // One copy of the tasks for each of the two, before its first change.
  const copies = readdirSync(join(garden, ".liurium", "backups"));
  expect(
    copies.filter((name) => name.startsWith("project-agents-")),
  ).toHaveLength(2);

  await one.leave();
  await two.leave();
});
