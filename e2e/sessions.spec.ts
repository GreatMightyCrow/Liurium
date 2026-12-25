import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./app";

// Sessions with a program that plays Claude Code (M5-007): the real start, pipe and job
// object, but no account and no network. `pnpm e2e:build` builds it.
const STAND_IN = resolve(
  import.meta.dirname,
  "../src-tauri/target/debug/examples/stand_in_agent.exe",
);

const goTo = (page: Page, name: string) =>
  page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name })
    .click();

const log = (page: Page) => page.getByRole("log", { name: "Session" });

/** A copy with a name of its own, so a test sees what is left of its own program. */
function program(folder: string): string {
  if (!existsSync(STAND_IN)) {
    throw new Error("build the stand-in program first (pnpm e2e:build)");
  }
  const copy = join(folder, `plays-claude-${String(Date.now())}.exe`);
  copyFileSync(STAND_IN, copy);
  return copy;
}

function running(exe: string): number {
  const name = basename(exe);
  const list = execFileSync(
    "tasklist",
    ["/FI", `IMAGENAME eq ${name}`, "/FO", "CSV", "/NH"],
    { encoding: "utf8" },
  );
  return list.split("\n").filter((line) => line.includes(name)).length;
}

/** Opens a project with a note and a secret, and chooses the program in Settings. */
async function prepare(page: Page, exe: string) {
  await goTo(page, "Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
  await goTo(page, "Settings");
  await page
    .getByRole("navigation", { name: "Settings sections" })
    .getByRole("button", { name: "Agents" })
    .click();
  await page.getByRole("button", { name: "Choose program…" }).click();
  await expect(page.getByText(basename(exe))).toBeVisible();
}

async function startSession(page: Page, text: string, level?: string) {
  await goTo(page, "Agents");
  await page.getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New Claude Code session" });
  await dialog.getByRole("textbox").fill(text);
  if (level !== undefined) {
    await dialog.getByRole("radio", { name: level }).click();
  }
  const start = dialog.getByRole("button", { name: "Start session" });
  await expect(start).toBeEnabled();
  await start.click();
  await expect(dialog).toHaveCount(0);
  await expect(log(page)).toBeVisible();
}

const closeWindow = (page: Page) =>
  page.getByRole("button", { name: "Close", exact: true }).last().click();

function garden(folder: string) {
  writeFileSync(join(folder, "Beds.md"), "Tomatoes by the wall.\n");
  writeFileSync(join(folder, ".env"), "PASSWORD=swordfish\n");
}

test("a session reads the project through Liurium, gets no secret, and Stop leaves nothing", async ({
  app,
}) => {
  const folder = app.folder("Garden-");
  garden(folder);
  const exe = program(app.folder("Program-"));
  const page = await app.launch({ pick: folder, agent: exe });
  await prepare(page, exe);
  await expect.poll(() => running(exe)).toBe(0);

  await startSession(page, "read Beds.md");

  await expect(log(page)).toContainText("Tomatoes by the wall.");
  await page.getByRole("button", { name: "Looked at 1 place" }).click();
  await expect(log(page).getByText("Beds.md", { exact: true })).toBeVisible();
  const session = page.getByRole("region", { name: "read Beds.md" });
  await expect(session.getByText("Read only")).toBeVisible();
  await expect(session.getByText(folder)).toBeVisible();

  const field = page.getByRole("textbox", { name: "Write to Claude Code" });
  await expect(session.getByText("Your turn")).toBeVisible();
  await field.fill("read .env");
  await field.press("Enter");
  await expect(log(page).getByText("Refused")).toBeVisible();
  await expect(log(page)).toContainText("Liurium keeps this from agents.");
  await expect(page.getByText("swordfish")).toHaveCount(0);

  // With a process of its own, which has to go as well.
  await expect(session.getByText("Your turn")).toBeVisible();
  await field.fill("child");
  await field.press("Enter");
  await expect(log(page)).toContainText("started ");
  expect(running(exe)).toBe(2);

  await page.getByRole("button", { name: "Stop", exact: true }).click();
  await expect(log(page)).toContainText("You stopped this session.");
  await expect(field).toHaveCount(0);
  await expect.poll(() => running(exe)).toBe(0);
});

/** Sends a message once it is the user's turn again. */
async function say(page: Page, text: string) {
  const field = page.getByRole("textbox", { name: "Write to Claude Code" });
  await expect(page.getByRole("button", { name: "Send" })).toBeDisabled();
  await field.fill(text);
  await expect(page.getByRole("button", { name: "Send" })).toBeEnabled();
  await field.press("Enter");
}

test("a session that may edit asks first, writes only on Allow, and Restore takes it back (M5-019)", async ({
  app,
}) => {
  const folder = app.folder("Garden-");
  garden(folder);
  const beds = join(folder, "Beds.md");
  const exe = program(app.folder("Program-"));
  const page = await app.launch({ pick: folder, agent: exe });
  await prepare(page, exe);

  await startSession(page, "hello", "Edit with approval");
  await expect(log(page)).toContainText("You said: hello");
  const session = page.getByRole("region", { name: "hello" });
  await expect(
    session.getByRole("button", { name: /^Edit with approval\./ }),
  ).toBeVisible();

  // Enter right after the question appears says no (T19).
  await say(page, "edit Beds.md|Tomatoes|Beans");
  const question = page.getByRole("region", { name: "Change Beds.md?" });
  const no = question.getByRole("button", { name: "No" });
  await expect(no).toBeFocused();
  await expect(
    page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("link", { name: "Agents, a session waits for your answer" }),
  ).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(log(page)).toContainText(
    "You said no to the change to Beds.md.",
  );
  await expect(question).toHaveCount(0);
  expect(readFileSync(beds, "utf8")).toBe("Tomatoes by the wall.\n");

  // An early click does nothing; Allow counts after the short wait.
  await say(page, "edit Beds.md|Tomatoes|Beans");
  const allow = question.getByRole("button", { name: "Allow", exact: true });
  await allow.click({ force: true });
  await page.waitForTimeout(300);
  expect(readFileSync(beds, "utf8")).toBe("Tomatoes by the wall.\n");
  await expect(allow).toBeEnabled();
  await allow.click();
  await expect(log(page).getByText("Changed", { exact: true })).toBeVisible();
  await expect
    .poll(() => readFileSync(beds, "utf8"))
    .toBe("Beans by the wall.\n");

  // A new file, and a blocked one that is refused without a question.
  await say(page, "write Seeds.md Sow in March");
  const create = page.getByRole("region", { name: "Create Seeds.md?" });
  await expect(
    create.getByRole("button", { name: "Allow", exact: true }),
  ).toBeEnabled();
  await create.getByRole("button", { name: "Allow", exact: true }).click();
  await expect(log(page).getByText("Created", { exact: true })).toBeVisible();
  expect(readFileSync(join(folder, "Seeds.md"), "utf8")).toBe("Sow in March");
  await say(page, "write .env PASSWORD=");
  await expect(log(page).getByText("Refused to change")).toBeVisible();
  expect(readFileSync(join(folder, ".env"), "utf8")).toBe(
    "PASSWORD=swordfish\n",
  );

  // Restore puts the old text back.
  const changed = page.getByRole("region", { name: "Changed by this session" });
  await changed.getByRole("button", { name: "Restore Beds.md" }).click();
  const restore = page.getByRole("dialog", { name: "Restore this file?" });
  await restore.getByRole("button", { name: "Restore file" }).click();
  await expect(page.getByText("File restored")).toBeVisible();
  await expect
    .poll(() => readFileSync(beds, "utf8"))
    .toBe("Tomatoes by the wall.\n");
  await expect(
    changed.getByRole("button", { name: "Restore Beds.md" }),
  ).toHaveCount(0);

  await page.getByRole("button", { name: "Stop", exact: true }).click();
  await expect(log(page)).toContainText("You stopped this session.");
  await expect.poll(() => running(exe)).toBe(0);
});

test("a second session cannot edit while the first may, and a lowered one is refused (M5-019)", async ({
  app,
}) => {
  const folder = app.folder("Garden-");
  garden(folder);
  const exe = program(app.folder("Program-"));
  const page = await app.launch({ pick: folder, agent: exe });
  await prepare(page, exe);
  await startSession(page, "hello", "Edit freely");
  await expect(log(page)).toContainText("You said: hello");

  // Edit freely writes an ordinary file without asking.
  await say(page, "write Plan.md Water daily");
  await expect(log(page).getByText("Created", { exact: true })).toBeVisible();
  expect(readFileSync(join(folder, "Plan.md"), "utf8")).toBe("Water daily");

  await page.getByRole("button", { name: "New session" }).click();
  const dialog = page.getByRole("dialog", { name: "New Claude Code session" });
  await expect(
    dialog.getByText(/Only one session at a time may/),
  ).toBeVisible();
  await expect(
    dialog.getByRole("radio", { name: "Edit freely" }),
  ).toBeDisabled();
  await dialog.getByRole("button", { name: "Cancel" }).click();

  // Lowered to Read only, a write is refused.
  await page.getByRole("button", { name: /^Edit freely\./ }).click();
  await page.getByRole("menuitem", { name: "Lower to Read only" }).click();
  await expect(
    page.getByRole("region", { name: "hello" }).getByText("Read only"),
  ).toBeVisible();
  await say(page, "write Plan.md Never");
  await expect(log(page)).toContainText("Not allowed at this session’s level.");
  expect(readFileSync(join(folder, "Plan.md"), "utf8")).toBe("Water daily");
});

test("leaving the project asks before it stops a session", async ({ app }) => {
  const meadow = app.folder("Meadow-");
  let page = await app.launch({ pick: meadow });
  await goTo(page, "Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
  const folder = app.folder("Garden-");
  garden(folder);
  const exe = program(app.folder("Program-"));
  page = await app.launch({ pick: folder, agent: exe });
  await prepare(page, exe);
  await startSession(page, "hello");
  await expect(log(page)).toContainText("You said: hello");

  await goTo(page, "Projects");
  const other = page.getByRole("button", {
    name: basename(meadow),
    exact: true,
  });
  await other.click();
  const question = page.getByRole("dialog", { name: "Stop agent sessions?" });
  await question.getByRole("button", { name: "Cancel" }).click();
  await expect(question).toHaveCount(0);
  expect(running(exe)).toBe(1);

  await other.click();
  await question
    .getByRole("button", { name: "Stop sessions and continue" })
    .click();
  await expect(question).toHaveCount(0);
  await expect(
    page.getByRole("region", { name: basename(meadow) }),
  ).toContainText("Open now");
  await expect.poll(() => running(exe)).toBe(0);
});

test("closing asks before it stops a session, and nothing is left", async ({
  app,
}) => {
  const folder = app.folder("Garden-");
  garden(folder);
  const exe = program(app.folder("Program-"));
  const page = await app.launch({ pick: folder, agent: exe });
  await prepare(page, exe);
  await startSession(page, "hello");
  await expect(log(page)).toContainText("You said: hello");

  await closeWindow(page);
  const question = page.getByRole("dialog", { name: "Stop agent sessions?" });
  await question.getByRole("button", { name: "Cancel" }).click();
  await expect(question).toHaveCount(0);
  expect(running(exe)).toBe(1);

  await closeWindow(page);
  await question.getByRole("button", { name: "Stop and close" }).click();
  await app.exited();
  await expect.poll(() => running(exe)).toBe(0);
});

test("a page that does not answer keeps neither the window nor a session", async ({
  app,
}) => {
  const folder = app.folder("Garden-");
  garden(folder);
  const exe = program(app.folder("Program-"));
  const page = await app.launch({ pick: folder, agent: exe });
  await prepare(page, exe);
  await startSession(page, "hello");
  await expect(log(page)).toContainText("You said: hello");
  await page.evaluate(() => {
    window.setTimeout(() => {
      const end = Date.now() + 20_000;
      while (Date.now() < end) {
        // Frozen, as a hung page is.
      }
    }, 0);
  });
  await page.waitForTimeout(200);

  app.closeFromWindows();

  await app.exited();
  await expect.poll(() => running(exe)).toBe(0);
});
