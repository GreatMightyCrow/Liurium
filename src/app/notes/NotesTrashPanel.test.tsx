import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import {
  deleteTrashedNote,
  emptyNotesTrash,
  restoreTrashedNote,
} from "../../lib/ipc/commands";
import type { NotesTrash } from "../../lib/ipc/bindings/NotesTrash";
import type { TrashedNote } from "../../lib/ipc/bindings/TrashedNote";
import { CommandFailure } from "../../lib/ipc/errors";
import { NotesTrashPanel, type TrashState } from "./NotesTrashPanel";

vi.mock("../../lib/ipc/commands", () => ({
  notesTrash: vi.fn(),
  restoreTrashedNote: vi.fn(),
  deleteTrashedNote: vi.fn(),
  emptyNotesTrash: vi.fn(),
}));

const restoreMock = vi.mocked(restoreTrashedNote);
const deleteMock = vi.mocked(deleteTrashedNote);
const emptyMock = vi.mocked(emptyNotesTrash);

function item(name: string, extra: Partial<TrashedNote> = {}): TrashedNote {
  return {
    id: `20261217T165500Z-${name}`,
    name,
    folderPath: "Ideas",
    folder: false,
    link: false,
    deleted: "2026-12-17T16:55:00Z",
    restorable: true,
    ...extra,
  };
}

function ready(
  items: TrashedNote[],
  extra: Partial<NotesTrash> = {},
): TrashState {
  return {
    status: "ready",
    trash: { items, total: items.length, readOnly: false, ...extra },
  };
}

function renderPanel(state: TrashState) {
  const onChanged = vi.fn();
  const onClose = vi.fn();
  render(
    <NotesTrashPanel state={state} onChanged={onChanged} onClose={onClose} />,
  );
  return { onChanged, onClose };
}

function row(name: string): HTMLElement {
  const found = screen
    .getAllByRole("listitem")
    .find((element) => element.textContent.includes(name));
  if (found === undefined) {
    throw new Error(`no row for ${name}`);
  }
  return found;
}

beforeEach(() => {
  vi.clearAllMocks();
});

test("items show their name, old place, and when they were deleted", () => {
  renderPanel(
    ready([
      item("plan.md"),
      item("Archive", { folder: true, folderPath: "" }),
      item("odd", { folderPath: null, deleted: null, restorable: false }),
    ]),
  );
  const panel = screen.getByRole("region", { name: "Trash" });
  expect(document.activeElement).toBe(
    within(panel).getByRole("heading", { name: "Trash" }),
  );
  // Read out with the name; a tooltip shows it.
  expect(row("plan.md").textContent).toMatch(
    /^plan\.md, from Ideas, deleted .*2026/,
  );
  expect(row("Archive").textContent).toContain("from the top of the project");
  expect(row("odd").textContent).toBe("odd, place unknown, time unknown");
  expect(
    within(row("plan.md")).getByRole("button", { name: "Restore to Ideas" }),
  ).toBeDefined();
  expect(
    within(row("odd")).queryByRole("button", { name: /^Restore/ }),
  ).toBeNull();
  expect(
    within(row("odd")).getByRole("button", { name: "Delete for good…" }),
  ).toBeDefined();
});

test("items stand under the day they were deleted", () => {
  const at = (daysAgo: number) => {
    const now = new Date();
    return new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() - daysAgo,
      0,
      0,
      1,
    ).toISOString();
  };
  renderPanel(
    ready([
      item("a.md", { deleted: at(0) }),
      item("b.md", { deleted: at(1) }),
      item("c.md", { deleted: at(2) }),
      item("d.md", { deleted: at(40) }),
      item("e.md", { deleted: null }),
    ]),
  );
  const groups = screen.getAllByRole("heading", { level: 3 }).map((heading) => [
    heading.textContent,
    ...within(heading.parentElement as HTMLElement)
      .getAllByRole("listitem")
      .map((element) => element.textContent.slice(0, 4)),
  ]);
  expect(groups).toEqual([
    ["Today", "a.md"],
    ["Yesterday", "b.md"],
    ["Older", "c.md", "d.md"],
    ["Time unknown", "e.md"],
  ]);
});

test("the empty, loading, failed, and write-protected states say so", () => {
  const { unmount } = render(
    <NotesTrashPanel state={ready([])} onChanged={vi.fn()} onClose={vi.fn()} />,
  );
  expect(screen.getByText(/The trash is empty\./)).toBeDefined();
  expect(screen.queryByRole("button", { name: "Empty trash…" })).toBeNull();
  unmount();

  const second = render(
    <NotesTrashPanel
      state={{ status: "loading" }}
      onChanged={vi.fn()}
      onClose={vi.fn()}
    />,
  );
  expect(screen.getByText("Looking into the trash…")).toBeDefined();
  second.unmount();

  const third = render(
    <NotesTrashPanel
      state={{ status: "failed", error: { kind: "readOnly" } }}
      onChanged={vi.fn()}
      onClose={vi.fn()}
    />,
  );
  expect(screen.getByRole("alert").textContent).toContain(
    "The trash could not be read.",
  );
  third.unmount();

  renderPanel(ready([item("plan.md")], { readOnly: true }));
  expect(screen.getByText(/This project is write-protected/)).toBeDefined();
  // Nothing in the list takes focus, so the list does, to scroll by keyboard.
  expect(screen.getByRole("list").closest("[tabindex='0']")).not.toBeNull();
  expect(screen.queryByRole("button", { name: /^Restore/ })).toBeNull();
  expect(screen.queryByRole("button", { name: "Delete for good…" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Empty trash…" })).toBeNull();
});

test("an item is restored to its place", async () => {
  restoreMock.mockResolvedValue({ state: "restored", path: "Ideas/plan.md" });
  const { onChanged } = renderPanel(ready([item("plan.md")]));
  fireEvent.click(
    within(row("plan.md")).getByRole("button", { name: /^Restore/ }),
  );
  expect(restoreMock).toHaveBeenCalledWith("20261217T165500Z-plan.md");
  expect((await screen.findByRole("status")).textContent).toBe(
    "“plan.md” is back.",
  );
  expect(onChanged).toHaveBeenCalled();
});

test("a taken place asks for another name, with a free one proposed", async () => {
  restoreMock.mockResolvedValueOnce({
    state: "taken",
    name: "plan.md",
    proposal: "plan 2.md",
  });
  const { onChanged } = renderPanel(ready([item("plan.md")]));
  fireEvent.click(
    within(row("plan.md")).getByRole("button", { name: /^Restore/ }),
  );
  const dialog = await screen.findByRole("dialog", {
    name: "“plan.md” already exists",
  });
  const field = within(dialog).getByRole("textbox", { name: "Restore as" });
  expect((field as HTMLInputElement).value).toBe("plan 2.md");

  // Taken again: the next free name is proposed.
  restoreMock.mockResolvedValueOnce({
    state: "taken",
    name: "plan 2.md",
    proposal: "plan 3.md",
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
  await waitFor(() => {
    expect((field as HTMLInputElement).value).toBe("plan 3.md");
  });
  expect(dialog.textContent).toContain("“plan 2.md” exists too.");

  restoreMock.mockResolvedValueOnce({
    state: "restored",
    path: "Ideas/plan 3.md",
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "Restore" }));
  expect(restoreMock).toHaveBeenLastCalledWith(
    "20261217T165500Z-plan.md",
    "plan 3.md",
  );
  await waitFor(() => {
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  expect(screen.getByRole("status").textContent).toBe(
    "“plan.md” is back as Ideas/plan 3.md.",
  );
  expect(onChanged).toHaveBeenCalled();
});

test("deleting for good asks first and names the item", async () => {
  deleteMock.mockResolvedValue();
  const { onChanged } = renderPanel(
    ready([item("plan.md"), item("Archive", { folder: true })]),
  );
  fireEvent.click(
    within(row("Archive")).getByRole("button", { name: "Delete for good…" }),
  );
  let dialog = await screen.findByRole("dialog", {
    name: "Delete “Archive” for good?",
  });
  expect(dialog.textContent).toContain(
    "The folder and everything in it cannot be restored afterwards.",
  );
  fireEvent.click(within(dialog).getByRole("button", { name: "Keep" }));
  await waitFor(() => {
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  expect(deleteMock).not.toHaveBeenCalled();

  fireEvent.click(
    within(row("plan.md")).getByRole("button", { name: "Delete for good…" }),
  );
  dialog = await screen.findByRole("dialog", {
    name: "Delete “plan.md” for good?",
  });
  fireEvent.click(
    within(dialog).getByRole("button", { name: "Delete for good" }),
  );
  expect(deleteMock).toHaveBeenCalledWith("20261217T165500Z-plan.md");
  expect((await screen.findByRole("status")).textContent).toBe(
    "“plan.md” is gone.",
  );
  expect(onChanged).toHaveBeenCalled();
});

test("a link is said to be one and can only be deleted", async () => {
  renderPanel(
    ready([item("Out", { link: true, folder: false, restorable: false })]),
  );
  expect(row("Out").textContent).toContain(
    "A link to another place, it can only be deleted",
  );
  expect(
    within(row("Out")).queryByRole("button", { name: /^Restore/ }),
  ).toBeNull();
  fireEvent.click(
    within(row("Out")).getByRole("button", { name: "Delete for good…" }),
  );
  const dialog = await screen.findByRole("dialog");
  expect(dialog.textContent).toContain(
    "The link is removed; what it points to stays.",
  );
});

test("emptying asks with the count and says what stayed", async () => {
  emptyMock.mockResolvedValue({ removed: 1, left: 1 });
  renderPanel(ready([item("a.md"), item("b.md")], { total: 1200 }));
  expect(
    screen.getByText(
      "Not shown: 1,198 older. Restore or delete newer items to see more.",
    ),
  ).toBeDefined();
  fireEvent.click(screen.getByRole("button", { name: "Empty trash…" }));
  const dialog = await screen.findByRole("dialog", {
    name: "Empty the trash?",
  });
  expect(dialog.textContent).toContain(
    "All 1,200 items in the trash are deleted for good.",
  );
  fireEvent.click(within(dialog).getByRole("button", { name: "Empty trash" }));
  expect(emptyMock).toHaveBeenCalledTimes(1);
  expect((await screen.findByRole("status")).textContent).toBe(
    "1 item deleted. 1 item could not be deleted; it may be write-protected or open in another program.",
  );
});

test("focus stays in the panel after an action and returns to the button after Keep", async () => {
  restoreMock.mockResolvedValue({ state: "restored", path: "Ideas/a.md" });
  deleteMock.mockResolvedValue(undefined);
  renderPanel(ready([item("a.md"), item("b.md")]));
  const heading = screen.getByRole("heading", { name: "Trash" });

  const restoreButton = within(row("a.md")).getByRole("button", {
    name: "Restore to Ideas",
  });
  restoreButton.focus();
  fireEvent.click(restoreButton);
  await screen.findByText("“a.md” is back.");
  expect(document.activeElement).toBe(heading);

  const deleteButton = within(row("b.md")).getByRole("button", {
    name: "Delete for good…",
  });
  deleteButton.focus();
  fireEvent.click(deleteButton);
  fireEvent.click(await screen.findByRole("button", { name: "Keep" }));
  await waitFor(() => {
    expect(document.activeElement).toBe(deleteButton);
  });

  fireEvent.click(deleteButton);
  fireEvent.click(
    await screen.findByRole("button", { name: "Delete for good" }),
  );
  await screen.findByText("“b.md” is gone.");
  await waitFor(() => {
    expect(document.activeElement).toBe(heading);
  });
});

test("emptying a trash with one item speaks of one", async () => {
  renderPanel(ready([item("a.md")]));
  fireEvent.click(screen.getByRole("button", { name: "Empty trash…" }));
  expect((await screen.findByRole("dialog")).textContent).toContain(
    "The one item in the trash is deleted for good. It cannot be restored afterwards.",
  );
});

test("a failed action says why", async () => {
  deleteMock.mockRejectedValue(
    new CommandFailure("delete_trashed_note", { kind: "readOnly" }),
  );
  renderPanel(ready([item("plan.md")]));
  fireEvent.click(screen.getByRole("button", { name: "Delete for good…" }));
  fireEvent.click(
    within(await screen.findByRole("dialog")).getByRole("button", {
      name: "Delete for good",
    }),
  );
  expect((await screen.findByRole("alert")).textContent).toBe(
    "“plan.md” was not deleted. This file or folder is write-protected. Nothing was changed.",
  );
});

test("Escape closes the panel", () => {
  const { onClose } = renderPanel(ready([item("plan.md")]));
  fireEvent.keyDown(screen.getByRole("heading", { name: "Trash" }), {
    key: "Escape",
  });
  expect(onClose).toHaveBeenCalledTimes(1);
});
