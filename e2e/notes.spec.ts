import { existsSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./app";

async function openArea(page: Page, name: string) {
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name })
    .click();
  await expect(page.getByRole("heading", { level: 1, name })).toBeFocused();
}

function write(folder: string, rel: string, text: string) {
  const path = join(folder, rel);
  mkdirSync(join(path, ".."), { recursive: true });
  writeFileSync(path, text);
}

test("the Notes page lists the project's notes and leaves package folders out", async ({
  app,
}) => {
  const folder = app.folder("Garden-");
  write(folder, "README.md", "# Garden\n");
  write(folder, "Ideas/Plan.markdown", "plan\n");
  write(folder, "Ideas/sketch.txt", "not a note\n");
  write(folder, "node_modules/pkg/README.md", "package docs\n");
  write(folder, ".obsidian/notes.md", "settings\n");

  let page = await app.launch({ pick: folder });
  await openArea(page, "Notes");
  await expect(
    page.getByRole("heading", { name: "No project is open" }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Go to Projects" }).click();
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();

  await openArea(page, "Notes");
  await expect(page.getByText("2 notes", { exact: true })).toBeVisible();
  // On Notes the app sidebar shrinks to its icons (M3-014); the names stay links.
  await expect(page.locator("[data-sidebar=collapsed]")).toHaveCount(1);
  await expect(
    page
      .getByRole("navigation", { name: "Primary" })
      .getByRole("link", { name: "Projects" }),
  ).toBeVisible();
  const tree = page.getByRole("navigation", {
    name: "Notes in this project",
  });
  await expect(tree.getByRole("link")).toHaveText(["README.md"]);
  await tree.getByRole("button", { name: "Ideas", exact: true }).click();
  await expect(tree.getByRole("link")).toHaveText([
    "Plan.markdown",
    "README.md",
  ]);

  // After a restart the list comes from the walk again, with the new note.
  write(folder, "Ideas/Next.md", "next\n");
  page = await app.launch();
  await expect(
    page.getByRole("heading", { level: 1, name: "Dashboard" }),
  ).toBeVisible();
  await openArea(page, "Notes");
  await expect(page.getByText("3 notes", { exact: true })).toBeVisible();

  // The cache lives in the app data folder, never in the project.
  const caches = readdirSync(join(app.dataDir, "cache")).filter((name) =>
    name.endsWith(".db"),
  );
  expect(caches).toHaveLength(1);
  expect(readdirSync(folder).sort()).toEqual([
    ".liurium",
    ".obsidian",
    "Ideas",
    "README.md",
    "node_modules",
  ]);
  expect(existsSync(join(folder, ".liurium", "cache"))).toBe(false);
});

test("the columns are dragged to another width, which a restart keeps", async ({
  app,
}) => {
  const folder = app.folder("Columns-");
  write(folder, "README.md", "# Columns\n");

  let page = await app.launch({ pick: folder });
  await openArea(page, "Projects");
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();

  const divider = (name: string) => page.getByRole("separator", { name });
  const drag = async (name: string, by: number) => {
    const box = await divider(name).boundingBox();
    if (box === null) {
      throw new Error(`no divider "${name}"`);
    }
    const [x, y] = [box.x + 2, box.y + box.height / 2];
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + by / 2, y);
    await page.mouse.move(x + by, y);
    await page.mouse.up();
  };
  /** Where the line is, from the window's left edge. */
  const place = async (name: string) =>
    Math.round(((await divider(name).boundingBox())?.x ?? -3) + 2);

  expect(await place("Sidebar width")).toBe(240);
  await drag("Sidebar width", 60);
  await expect.poll(() => place("Sidebar width")).toBe(300);
  // Not further than its limit.
  await drag("Sidebar width", -250);
  await expect.poll(() => place("Sidebar width")).toBe(180);

  // On Notes the sidebar is a strip of 56 pixels and has no divider.
  await openArea(page, "Notes");
  await expect(divider("Sidebar width")).toHaveCount(0);
  await expect.poll(() => place("Note list width")).toBe(56 + 280);
  await drag("Note list width", 100);
  await expect.poll(() => place("Note list width")).toBe(56 + 380);

  page = await app.launch();
  await openArea(page, "Notes");
  await expect.poll(() => place("Note list width")).toBe(56 + 380);
  await divider("Note list width").dblclick();
  await expect.poll(() => place("Note list width")).toBe(56 + 280);
  await openArea(page, "Projects");
  await expect.poll(() => place("Sidebar width")).toBe(180);

  // A wide list in a narrow window: the local graph goes below the note, and
  // nothing has to be scrolled sideways.
  await openArea(page, "Notes");
  await page
    .getByRole("navigation", { name: "Notes in this project" })
    .getByRole("link", { name: "README.md" })
    .click();
  await page.getByRole("button", { name: "Show local graph" }).click();
  await divider("Note list width").press("End");
  await page.setViewportSize({ width: 700, height: 500 });
  const graph = page.getByRole("complementary", { name: "Local graph" });
  await expect.poll(async () => (await graph.boundingBox())?.width).toBe(240);
  const sideways = await page
    .getByRole("main")
    .evaluate((main) => main.scrollWidth - main.clientWidth);
  expect(sideways).toBe(0);
});
