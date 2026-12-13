import { mkdirSync, utimesSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "./app";

function write(folder: string, rel: string, text: string, minutesAgo: number) {
  const path = join(folder, rel);
  mkdirSync(join(path, ".."), { recursive: true });
  writeFileSync(path, text);
  const when = new Date(Date.now() - minutesAgo * 60_000);
  utimesSync(path, when, when);
}

test("the dashboard shows the open project's recent notes and opens them", async ({
  app,
}) => {
  const folder = app.folder("Garden-");
  write(folder, "Old.md", "# Old\n", 60);
  write(folder, "Ideas/Plan.md", "# Plan\n", 5);
  write(folder, "README.md", "# Garden\n", 30);

  const page = await app.launch({ pick: folder });
  await expect(
    page.getByRole("heading", { level: 1, name: "Dashboard" }),
  ).toBeVisible();
  const recent = page.getByRole("region", { name: "Recently edited" });
  await expect(
    recent.getByText("No project is open. Open one to see its notes here."),
  ).toBeVisible();

  await recent.getByRole("button", { name: "Go to Projects" }).click();
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name: "Dashboard" })
    .click();

  const links = recent.getByRole("link");
  await expect(links).toHaveCount(3);
  await expect(links.nth(0)).toContainText("Plan.md");
  await expect(links.nth(0)).toContainText("Ideas · ");
  await expect(links.nth(1)).toContainText("README.md");
  await expect(links.nth(2)).toContainText("Old.md");

  // A note written outside Liurium shows without leaving the page.
  write(folder, "Outside.md", "# Outside\n", 0);
  await expect(links.nth(0)).toContainText("Outside.md");

  await links.filter({ hasText: "README.md" }).click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Notes" }),
  ).toBeVisible();
  await expect(page).toHaveURL(/#\/notes\/README\.md$/);
});

/** Today on this computer's calendar, as a date field takes it. */
function today(): string {
  const now = new Date();
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${String(now.getFullYear())}-${month}-${day}`;
}

test("the dashboard's day line, task, project and search widgets lead to their pages", async ({
  app,
}) => {
  const folder = app.folder("Yard-");
  write(
    folder,
    "Ideas/Plan.md",
    "# Plan\n\nThe tomatoes grow by the wall.\n",
    5,
  );

  const page = await app.launch({ pick: folder });
  const nav = (name: string) =>
    page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("link", { name })
      .click();
  await nav("Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();

  // Two tasks, one due today.
  await nav("Tasks");
  const todo = page.getByRole("region", { name: "To do" });
  await todo.getByRole("button", { name: "Add task" }).click();
  const title = todo.getByRole("textbox", { name: "Task title" });
  for (const name of ["Water the beds", "Someday"]) {
    await title.fill(name);
    await title.press("Enter");
    await expect(
      page.getByRole("button", { name: new RegExp(`^${name}`) }),
    ).toBeVisible();
  }
  await title.press("Escape");
  await page.getByRole("button", { name: /^Water the beds/ }).click();
  const panel = page.getByRole("region", { name: "Task" });
  await panel.getByLabel("Due").fill(today());
  await panel.getByRole("button", { name: "Close task" }).click();
  await expect(
    page.getByRole("button", { name: /^Water the beds/ }),
  ).toContainText("Due:");

  await nav("Dashboard");
  await expect(page.getByText(/^1 task due today in Yard-/)).toBeVisible();
  const due = page.getByRole("region", {
    name: "Overdue, today and the next 7 days",
  });
  const water = due.getByRole("button", { name: "Water the beds" });
  // `has` is looked for inside each row, so it must not start from the region.
  const row = due
    .getByRole("row")
    .filter({ has: page.getByRole("button", { name: "Water the beds" }) });
  await expect(row.getByRole("cell")).toHaveText([
    "Water the beds",
    "Today",
    "",
    "To do",
  ]);
  await expect(due.getByRole("button")).toHaveCount(1);
  const overview = page.getByRole("region", { name: "Board" });
  await expect(overview.locator("dl > div").first()).toHaveText("To do2");
  const projects = page.getByRole("region", { name: "Projects" });
  await expect(projects.getByText("Open now")).toBeVisible();

  // The search field in the header hands its words to the Notes page's Search tab.
  const field = page
    .getByRole("search")
    .getByRole("searchbox", { name: "Search notes" });
  await field.fill("tomatoes");
  await field.press("Enter");
  await expect(page).toHaveURL(/#\/notes$/);
  await expect(page.getByRole("tab", { name: "Search" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await expect(
    page.getByRole("searchbox", { name: "Search notes" }),
  ).toHaveValue("tomatoes");
  await expect(page.getByRole("button", { name: /Plan\.md/ })).toBeVisible();

  // A due task opens in the board's side panel.
  await nav("Dashboard");
  await water.click();
  await expect(page).toHaveURL(/#\/tasks$/);
  await expect(panel).toBeVisible();
  await expect(panel.getByLabel("Due")).toHaveValue(today());
});

test("the dashboard keeps its arrangement after a restart", async ({ app }) => {
  let page = await app.launch();
  const regions = page.locator("[data-widget]");
  await expect(regions).toHaveCount(4);

  await page.getByRole("button", { name: "Customize" }).click();
  const dialog = page.getByRole("dialog", { name: "Customize dashboard" });
  await dialog.getByRole("checkbox", { name: "Board" }).uncheck();
  await dialog.getByRole("button", { name: "Move Projects up" }).click();
  await dialog.getByRole("button", { name: "Move Projects up" }).click();
  await dialog.getByRole("button", { name: "Done" }).click();
  await expect(dialog).toBeHidden();
  const arranged = ["recentNotes", "recentProjects", "dueTasks"];
  await expect
    .poll(() =>
      regions.evaluateAll((all) =>
        all.map((each) => each.getAttribute("data-widget")),
      ),
    )
    .toEqual(arranged);

  page = await app.launch();
  await expect(
    page.getByRole("heading", { level: 1, name: "Dashboard" }),
  ).toBeVisible();
  await expect
    .poll(() =>
      page
        .locator("[data-widget]")
        .evaluateAll((all) =>
          all.map((each) => each.getAttribute("data-widget")),
        ),
    )
    .toEqual(arranged);

  // Reset brings back the default, also after the next restart.
  await page.getByRole("button", { name: "Customize" }).click();
  await page
    .getByRole("dialog", { name: "Customize dashboard" })
    .getByRole("button", { name: "Reset to default" })
    .click();
  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(page.locator("[data-widget]")).toHaveCount(4);
  page = await app.launch();
  await expect(page.locator("[data-widget]")).toHaveCount(4);
});
