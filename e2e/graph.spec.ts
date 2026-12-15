import { writeFileSync } from "node:fs";
import { join } from "node:path";
import type { Page } from "@playwright/test";
import { expect, test } from "./app";

/** Error lines the page writes to its console; CSP refusals land here. */
function errorsOf(page: Page): string[] {
  const said: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") said.push(message.text());
  });
  return said;
}

async function addProject(page: Page) {
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name: "Projects" })
    .click();
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
}

const goTo = (page: Page, name: string) =>
  page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name })
    .click();

/** Canvas pixels that are not see-through: the drawing put something there. */
const inkedPixels = (page: Page) =>
  page.evaluate(() => {
    const canvas = document.querySelector("canvas");
    const context = canvas?.getContext("2d");
    if (!canvas || !context) return 0;
    const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
    let inked = 0;
    for (let at = 3; at < data.length; at += 4) if (data[at] > 0) inked++;
    return inked;
  });

function garden(app: { folder: (prefix: string) => string }) {
  const folder = app.folder("Garden-");
  writeFileSync(join(folder, "Plan.md"), "# Plan\n\nSee [[Seeds]]. #garden\n");
  writeFileSync(join(folder, "Seeds.md"), "# Seeds\n");
  writeFileSync(join(folder, "Old.md"), "# Old\n");
  return folder;
}

test("the Graph page lays the notes out in its worker, draws them, and opens a note", async ({
  app,
}) => {
  const page = await app.launch({ pick: garden(app) });
  const errors = errorsOf(page);
  await addProject(page);
  const styles = await page.evaluate(
    () => document.querySelectorAll("style").length,
  );

  await goTo(page, "Graph");
  const drawing = page.getByRole("application", { name: "Graph of 3 notes" });
  await expect(drawing).toBeVisible();
  await expect.poll(() => inkedPixels(page)).toBeGreaterThan(0);

  // Keyboard: the first arrow selects the most linked node, the panel lists its links.
  await drawing.focus();
  await page.keyboard.press("ArrowRight");
  const panel = page.getByRole("complementary", { name: "Selected node" });
  await expect(
    panel.getByRole("heading", { level: 2, name: "Plan" }),
  ).toBeVisible();
  await panel.getByRole("button", { name: /^Seeds/ }).click();
  await expect(
    panel.getByRole("heading", { level: 2, name: "Seeds" }),
  ).toBeVisible();
  await panel.getByRole("button", { name: "Open note" }).click();

  await expect(
    page.getByRole("heading", { level: 2, name: "Seeds.md", exact: true }),
  ).toBeVisible();
  // The worker came from its own file and nothing was refused or inserted.
  expect(errors).toEqual([]);
  expect(
    await page.evaluate(() => document.querySelectorAll("style").length),
  ).toBe(styles);
});

test("the local graph shows beside a note, and the note's header leads to the Graph page", async ({
  app,
}) => {
  const page = await app.launch({ pick: garden(app) });
  const errors = errorsOf(page);
  await addProject(page);
  await goTo(page, "Notes");
  await page
    .getByRole("navigation", { name: "Notes in this project" })
    .getByRole("link", { name: "Plan.md" })
    .click();

  await page.getByRole("button", { name: "Show local graph" }).click();
  const column = page.getByRole("complementary", { name: "Local graph" });
  await expect(
    column.getByRole("application", { name: "Local graph of Plan" }),
  ).toBeVisible();
  await expect(column).toContainText("2 linked.");
  await expect.poll(() => inkedPixels(page)).toBeGreaterThan(0);

  await page.getByRole("button", { name: "Show in Graph" }).click();
  await expect(
    page
      .getByRole("complementary", { name: "Selected node" })
      .getByRole("heading", { level: 2, name: "Plan" }),
  ).toBeVisible();
  expect(errors).toEqual([]);
});

test("filters narrow the graph, and a note shown from the tree clears those that hide it", async ({
  app,
}) => {
  const page = await app.launch({ pick: garden(app) });
  const errors = errorsOf(page);
  await addProject(page);
  await goTo(page, "Graph");
  const bar = page.getByRole("search", { name: "Filter the graph" });
  const count = bar.getByRole("status");

  await bar.getByRole("button", { name: "With tag" }).click();
  await page.getByRole("menuitemcheckbox", { name: "#garden" }).click();
  await page.keyboard.press("Escape");
  await expect(count).toHaveText("2 of 4 nodes");

  await page
    .getByRole("application", { name: "Graph of 3 notes" })
    .press("ArrowRight");
  await bar.getByRole("button", { name: "Clear filters" }).click();
  await bar.getByRole("button", { name: "Nearby" }).click();
  await page.getByRole("menuitemradio", { name: "1 link away" }).click();
  await expect(count).toHaveText("3 of 4 nodes, within 1 link of Plan");

  await goTo(page, "Notes");
  await page
    .getByRole("navigation", { name: "Notes in this project" })
    .getByRole("button", { name: "Actions for Old.md" })
    .click();
  await page.getByRole("menuitem", { name: "Show in Graph" }).click();
  await expect(
    page
      .getByRole("complementary", { name: "Selected node" })
      .getByRole("heading", { level: 2, name: "Old" }),
  ).toBeVisible();
  await expect(count).toHaveText("");
  await expect.poll(() => inkedPixels(page)).toBeGreaterThan(0);
  expect(errors).toEqual([]);
});
