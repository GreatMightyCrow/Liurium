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

async function addProject(page: Page) {
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name: "Projects" })
    .click();
  await page.getByRole("button", { name: "Add project folder" }).click();
  await expect(page.getByText("Open now")).toBeVisible();
}

async function openNotes(page: Page) {
  await page
    .getByRole("navigation", { name: "Primary" })
    .getByRole("link", { name: "Notes" })
    .click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Notes" }),
  ).toBeFocused();
}

function tree(page: Page) {
  return page.getByRole("navigation", { name: "Notes in this project" });
}

async function trashFromTree(page: Page, name: string, isFolder: boolean) {
  const item = isFolder
    ? tree(page).getByRole("button", { name, exact: true })
    : tree(page).getByRole("link", { name });
  await item.focus();
  await page.keyboard.press("Delete");
  const dialog = page.getByRole("dialog", { name: `Delete “${name}”?` });
  await dialog.getByRole("button", { name: "Move to trash" }).click();
  await expect(dialog).toBeHidden();
}

function row(page: Page, name: string) {
  return page
    .getByRole("region", { name: "Trash" })
    .getByRole("listitem")
    .filter({ hasText: name });
}

test("trashed notes and folders are listed, restored, and deleted for good on the Notes page", async ({
  app,
}) => {
  const folder = app.folder("Trash-");
  mkdirSync(join(folder, "Ideas"));
  writeFileSync(join(folder, "Ideas", "Plan.md"), "plan");
  writeFileSync(join(folder, "Ideas", "Draft.md"), "draft");
  writeFileSync(join(folder, "Roadmap.md"), "roadmap");
  writeFileSync(join(folder, "Old.md"), "old");

  const page = await app.launch({ pick: folder });
  await addProject(page);
  await openNotes(page);

  const trashButton = page.getByRole("button", { name: /^Trash \(\d+\)$/ });
  await expect(trashButton).toHaveText("Trash (0)");
  await trashFromTree(page, "Ideas", true);
  await trashFromTree(page, "Roadmap.md", false);
  await trashFromTree(page, "Old.md", false);
  await expect(trashButton).toHaveText("Trash (3)");

  await trashButton.click();
  const panel = page.getByRole("region", { name: "Trash" });
  await expect(panel.getByRole("heading", { name: "Trash" })).toBeFocused();
  await expect(row(page, "Ideas")).toContainText("Top of the project");

  // A folder comes back with what was in it, and the tree shows it again.
  await row(page, "Ideas").getByRole("button", { name: "Restore" }).click();
  await expect(panel.getByRole("status")).toHaveText("“Ideas” is back.");
  await expect(
    tree(page).getByRole("button", { name: "Ideas", exact: true }),
  ).toBeVisible();
  expect(readFileSync(join(folder, "Ideas", "Plan.md"), "utf8")).toBe("plan");
  expect(readFileSync(join(folder, "Ideas", "Draft.md"), "utf8")).toBe("draft");

  // A taken place is never replaced: another name is proposed.
  writeFileSync(join(folder, "Roadmap.md"), "new roadmap");
  await row(page, "Roadmap.md")
    .getByRole("button", { name: "Restore" })
    .click();
  const restoreAs = page.getByRole("dialog", { name: "Restore “Roadmap.md”" });
  await expect(restoreAs.getByRole("textbox", { name: "Name" })).toHaveValue(
    "Roadmap 2.md",
  );
  await restoreAs.getByRole("button", { name: "Restore" }).click();
  await expect(restoreAs).toBeHidden();
  expect(readFileSync(join(folder, "Roadmap.md"), "utf8")).toBe("new roadmap");
  expect(readFileSync(join(folder, "Roadmap 2.md"), "utf8")).toBe("roadmap");

  // Deleting for good asks first; keeping changes nothing.
  await row(page, "Old.md")
    .getByRole("button", { name: "Delete for good…" })
    .click();
  let ask = page.getByRole("dialog", { name: "Delete “Old.md” for good?" });
  await ask.getByRole("button", { name: "Keep" }).click();
  await expect(ask).toBeHidden();
  await expect(trashButton).toHaveText("Trash (1)");
  await row(page, "Old.md")
    .getByRole("button", { name: "Delete for good…" })
    .click();
  ask = page.getByRole("dialog", { name: "Delete “Old.md” for good?" });
  await ask.getByRole("button", { name: "Delete for good" }).click();
  await expect(panel.getByRole("status")).toHaveText("“Old.md” is gone.");
  await expect(trashButton).toHaveText("Trash (0)");
  const trash = join(folder, ".liurium", "trash");
  expect(readdirSync(trash)).toEqual([]);

  // Emptying takes everything at once, after a question.
  await trashFromTree(page, "Roadmap 2.md", false);
  await trashFromTree(page, "Ideas", true);
  await expect(trashButton).toHaveText("Trash (2)");
  await panel.getByRole("button", { name: "Empty trash…" }).click();
  ask = page.getByRole("dialog", { name: "Empty the trash?" });
  await expect(ask).toContainText("All 2 items in the trash");
  await ask.getByRole("button", { name: "Empty trash" }).click();
  await expect(panel.getByRole("status")).toHaveText("2 items deleted.");
  await expect(panel).toContainText("The trash is empty.");
  expect(readdirSync(trash)).toEqual([]);
  expect(existsSync(join(folder, "Roadmap.md"))).toBe(true);

  await panel.getByRole("heading", { name: "Trash" }).focus();
  await page.keyboard.press("Escape");
  await expect(panel).toBeHidden();
  await expect(trashButton).toBeFocused();
});
