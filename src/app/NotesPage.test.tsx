import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { Router, useLocation } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import {
  listNotes,
  type NoteEntry,
  type NotesView,
  openProject,
  projectTags,
  searchNotes,
  type SkippedNotes,
  waitNoteChanges,
} from "../lib/ipc/commands";
import { CommandFailure } from "../lib/ipc/errors";
import { axeViolations } from "../test/axe";
import {
  NotesPage,
  noteHref,
  notePathOf,
  SHOWN_NOTES,
  skippedText,
} from "./NotesPage";
import { requestSearch } from "./notes/searchRequest";

vi.mock("../lib/ipc/commands", () => ({
  listNotes: vi.fn(),
  projectTags: vi.fn(),
  searchNotes: vi.fn(),
  openProject: vi.fn(),
  propertyKinds: vi.fn(() => Promise.resolve([])),
  waitNoteChanges: vi.fn(),
  checkNoteChanges: vi.fn(() => Promise.resolve()),
  notesTrash: vi.fn(() =>
    Promise.resolve({
      items: [
        {
          id: "20261217T165500Z",
          name: "old.md",
          folderPath: "",
          folder: false,
          link: false,
          deleted: "2026-12-17T16:55:00Z",
          restorable: true,
        },
      ],
      total: 1,
      readOnly: false,
    }),
  ),
}));

const listNotesMock = vi.mocked(listNotes);
const projectTagsMock = vi.mocked(projectTags);
const waitMock = vi.mocked(waitNoteChanges);

const NOTHING_SKIPPED: SkippedNotes = {
  linksOutside: 0,
  brokenLinks: 0,
  badNames: 0,
  unreadable: 0,
  tooDeep: 0,
  depthLimit: 64,
};

function note(path: string): NoteEntry {
  return {
    path,
    size: 10,
    modifiedMs: Date.UTC(2026, 10, 4, 9, 30),
    link: path.replace(/\.md$/, ""),
  };
}

function ready(
  notes: NoteEntry[],
  extra: Partial<Extract<NotesView, { state: "ready" }>> = {},
): NotesView {
  return {
    state: "ready",
    notes,
    skipped: NOTHING_SKIPPED,
    truncated: false,
    noteLimit: 100_000,
    emptyFolders: [],
    ...extra,
  };
}

function Location() {
  const [location] = useLocation();
  return <p data-testid="location">{location}</p>;
}

function renderPage(path = "/notes") {
  const { hook } = memoryLocation({ path });
  return render(
    <Router hook={hook}>
      <NotesPage />
      <Location />
    </Router>,
  );
}

function tree() {
  return screen.getByRole("navigation", { name: "Notes in this project" });
}

beforeEach(() => {
  listNotesMock.mockReset();
  projectTagsMock.mockReset();
  waitMock.mockReset();
  // No change outside unless a test says so.
  waitMock.mockImplementation(
    () =>
      new Promise(() => {
        // Stays open, as while nothing changes.
      }),
  );
});

test("a change outside refreshes the list and keeps the page in place", async () => {
  listNotesMock.mockResolvedValueOnce(ready([note("a.md")]));
  listNotesMock.mockResolvedValue(ready([note("a.md"), note("b.md")]));
  let changed: (count: number) => void = () => {
    // Set when the page waits.
  };
  waitMock.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        changed = resolve;
      }),
  );

  renderPage();
  await screen.findByText("1 note");

  changed(1);

  await screen.findByText("2 notes");
  expect(within(tree()).getByRole("link", { name: "b.md" })).toBeDefined();
  expect(screen.queryByText("Looking for notes…")).toBeNull();
});

test("tags are only asked for once the Tags tab is chosen", async () => {
  listNotesMock.mockResolvedValue(ready([note("a.md")]));
  projectTagsMock.mockResolvedValue([]);

  renderPage();
  await screen.findByText("1 note");
  expect(projectTagsMock).not.toHaveBeenCalled();

  fireEvent.click(screen.getByRole("tab", { name: "Tags" }));

  expect(await screen.findByText(/^No tags yet/)).toBeDefined();
  expect(projectTagsMock).toHaveBeenCalledTimes(1);
});

test("choosing a tag shows its notes and nested tags with folders open; clearing brings all back", async () => {
  listNotesMock.mockResolvedValue(
    ready([note("Ideas/Deep/Plan.md"), note("Home.md"), note("Other.md")]),
  );
  projectTagsMock.mockResolvedValue([
    { tag: "garden", notes: ["Home.md"] },
    { tag: "garden/roses", notes: ["Ideas/Deep/Plan.md"] },
  ]);

  renderPage();
  await screen.findByText("3 notes");
  fireEvent.click(screen.getByRole("tab", { name: "Tags" }));
  fireEvent.click(
    await screen.findByRole("button", { name: "#garden 2 notes" }),
  );

  expect(await screen.findByText("Showing notes tagged #garden")).toBeDefined();
  expect(await screen.findByText("2 of 3 notes")).toBeDefined();
  expect(within(tree()).getByRole("link", { name: "Plan.md" })).toBeDefined();
  expect(within(tree()).getByRole("link", { name: "Home.md" })).toBeDefined();
  expect(within(tree()).queryByRole("link", { name: "Other.md" })).toBeNull();

  fireEvent.click(screen.getByRole("button", { name: "Show all notes" }));

  expect(within(tree()).getByRole("link", { name: "Other.md" })).toBeDefined();
  expect(screen.getByText("3 notes")).toBeDefined();
});

test("a tag the Tags list no longer knows says so instead of an empty tree", async () => {
  listNotesMock.mockResolvedValue(ready([note("a.md")]));
  projectTagsMock.mockResolvedValueOnce([{ tag: "old", notes: ["a.md"] }]);
  projectTagsMock.mockResolvedValue([]);

  renderPage();
  await screen.findByText("1 note");
  fireEvent.click(screen.getByRole("tab", { name: "Tags" }));
  fireEvent.click(await screen.findByRole("button", { name: "#old 1 note" }));

  expect(await screen.findByText("No notes carry this tag.")).toBeDefined();
});

test("tags that cannot be read say why", async () => {
  listNotesMock.mockResolvedValue(ready([note("a.md")]));
  projectTagsMock.mockRejectedValue(
    new CommandFailure("project_tags", { kind: "internal" }),
  );

  renderPage();
  await screen.findByText("1 note");
  fireEvent.click(screen.getByRole("tab", { name: "Tags" }));

  const alert = await screen.findByRole("alert");
  expect(alert.textContent).toMatch(/^Tags could not be read\./);
});

test("while Rust walks the project, the page says it is looking", () => {
  listNotesMock.mockReturnValue(new Promise(() => undefined));

  renderPage();

  expect(screen.getByRole("status").textContent).toBe("Looking for notes…");
});

test("the notes are counted and shown as a tree, folders first and closed", async () => {
  listNotesMock.mockResolvedValue(
    ready([note("Ideas/Plan.md"), note("README.md"), note("Ideas/Deep/x.md")]),
  );

  renderPage();

  expect(await screen.findByText("3 notes")).toBeDefined();
  const ideas = within(tree()).getByRole("button", { name: "Ideas" });
  expect(ideas.getAttribute("aria-expanded")).toBe("false");
  expect(
    within(tree())
      .getByRole("link", { name: "README.md" })
      .getAttribute("href"),
  ).toBe("/notes/README.md");
  expect(within(tree()).queryByRole("link", { name: "Plan.md" })).toBeNull();

  fireEvent.click(ideas);
  expect(ideas.getAttribute("aria-expanded")).toBe("true");
  expect(
    within(tree()).getByRole("link", { name: "Plan.md" }).getAttribute("href"),
  ).toBe("/notes/Ideas/Plan.md");
  expect(within(tree()).getByRole("button", { name: "Deep" })).toBeDefined();
  expect(
    screen.getByText("Choose a note on the left to open it."),
  ).toBeDefined();
});

test("a search request opens the Search tab, and a result opens its note", async () => {
  listNotesMock.mockResolvedValue(
    ready([note("a.md"), note("Ideas/Garden.md")]),
  );
  vi.mocked(searchNotes).mockResolvedValue({
    notes: [
      {
        path: "Ideas/Garden.md",
        excerpt: { offset: 3, line: "so tomatoes", from: 3, to: 11 },
      },
    ],
    projects: [],
    shortWords: false,
  });
  renderPage();
  await screen.findByText("2 notes");

  act(() => {
    requestSearch();
  });

  expect(
    screen.getByRole("tab", { name: "Search" }).getAttribute("aria-selected"),
  ).toBe("true");
  const field = screen.getByRole("searchbox", { name: "Search notes" });
  expect(document.activeElement).toBe(field);
  fireEvent.change(field, { target: { value: "tomato" } });
  fireEvent.click(await screen.findByRole("button", { name: /Garden.md/ }));

  expect(screen.getByTestId("location").textContent).toBe(
    "/notes/Ideas/Garden.md",
  );
});

test("a search request with words from the dashboard searches for them at once", async () => {
  listNotesMock.mockResolvedValue(ready([note("a.md")]));
  vi.mocked(searchNotes).mockResolvedValue({
    notes: [],
    projects: [],
    shortWords: false,
  });
  // Asked before the page is there, as the dashboard does.
  requestSearch("garden plan");
  renderPage();
  await screen.findByText("1 note");

  expect(
    screen.getByRole("tab", { name: "Search" }).getAttribute("aria-selected"),
  ).toBe("true");
  const field = screen.getByRole<HTMLInputElement>("searchbox", {
    name: "Search notes",
  });
  expect(field.value).toBe("garden plan");
  await waitFor(() => {
    expect(vi.mocked(searchNotes)).toHaveBeenCalledWith("garden plan");
  });

  // A request without words keeps the words already there.
  act(() => {
    requestSearch();
  });
  expect(field.value).toBe("garden plan");
});

/** Searches for "tomato" and clicks the other project the search names. */
async function openOtherProjectFromSearch() {
  listNotesMock.mockResolvedValue(ready([note("a.md")]));
  vi.mocked(searchNotes).mockResolvedValue({
    notes: [],
    projects: [{ id: "other-id", name: "Tomato farm", open: false }],
    shortWords: false,
  });
  renderPage("/notes/a.md");
  await screen.findByText("1 note");
  act(() => {
    requestSearch("tomato");
  });
  fireEvent.click(await screen.findByRole("button", { name: /Tomato farm/ }));
  expect(vi.mocked(openProject)).toHaveBeenCalledWith("other-id");
}

test("another project opened from a search result shows its notes", async () => {
  vi.mocked(openProject).mockReset().mockResolvedValue({
    id: "other-id",
    name: "Tomato farm",
    folder: "D:\\Farm",
    readOnly: false,
    syncedBy: null,
  });
  await openOtherProjectFromSearch();
  const asked = listNotesMock.mock.calls.length;

  await waitFor(() => {
    expect(screen.getByTestId("location").textContent).toBe("/notes");
  });
  // The note list is asked for again, now for the other project.
  expect(listNotesMock.mock.calls.length).toBeGreaterThan(asked);
});

test("a project that cannot be opened from a search result leads to the Projects page", async () => {
  vi.mocked(openProject)
    .mockReset()
    .mockRejectedValue(
      new CommandFailure("open_project", { kind: "notFound" }),
    );
  await openOtherProjectFromSearch();

  await waitFor(() => {
    expect(screen.getByTestId("location").textContent).toBe("/projects");
  });
});

test("the folders above the open note start open, and the note is marked", async () => {
  listNotesMock.mockResolvedValue(ready([note("Ideas/Deep/x.md")]));

  renderPage("/notes/Ideas/Deep/x.md");

  await screen.findByText("1 note");
  const link = within(tree()).getByRole("link", { name: "x.md" });
  expect(link.getAttribute("aria-current")).toBe("page");
});

test("empty folders show up too", async () => {
  listNotesMock.mockResolvedValue(ready([], { emptyFolders: ["New"] }));

  renderPage();

  expect(await screen.findByText("No notes yet")).toBeDefined();
  expect(within(tree()).getByRole("button", { name: "New" })).toBeDefined();
  expect(screen.getByRole("button", { name: "New note" })).toBeDefined();
});

test("one note is counted in the singular", async () => {
  listNotesMock.mockResolvedValue(ready([note("a.md")]));

  renderPage();

  expect(await screen.findByText("1 note")).toBeDefined();
});

test("skipped items and the note limit are said in plain words", async () => {
  listNotesMock.mockResolvedValue(
    ready([note("a.md")], {
      truncated: true,
      skipped: { ...NOTHING_SKIPPED, linksOutside: 2, badNames: 1 },
    }),
  );

  renderPage();

  await screen.findByText("1 note");
  const status = screen.getByRole("status");
  expect(status.textContent).toContain(
    "This project holds more than 100,000 notes. Liurium lists the first 100,000.",
  );
  expect(status.textContent).toContain(
    "Not included: 2 links leading outside the project, 1 name that Windows does not allow.",
  );
});

test("every skip reason has its own words", () => {
  expect(skippedText(NOTHING_SKIPPED)).toBeNull();
  expect(
    skippedText({
      linksOutside: 1,
      brokenLinks: 3,
      badNames: 2,
      unreadable: 1,
      tooDeep: 1,
      depthLimit: 64,
    }),
  ).toBe(
    "Not included: 1 link leading outside the project, 3 links leading nowhere, 2 names that Windows does not allow, 1 item Liurium could not read, 1 folder nested deeper than 64 levels.",
  );
});

test(`only the first ${String(SHOWN_NOTES)} notes are listed, the rest are counted`, async () => {
  const many = Array.from({ length: SHOWN_NOTES + 5 }, (_, n) =>
    note(`n${String(n).padStart(4, "0")}.md`),
  );
  listNotesMock.mockResolvedValue(ready(many));

  renderPage();

  expect(await screen.findByText("1,005 notes")).toBeDefined();
  expect(within(tree()).getAllByRole("link")).toHaveLength(SHOWN_NOTES);
  expect(screen.getByText("And 5 more notes not shown here.")).toBeDefined();
  // A thousand real rows in jsdom took 7 s on the CI runner before the shared row
  // menu (M3-004), 1.5 s locally after it; the default 5 s is too tight for jsdom
  // there, not for the app.
}, 20_000);

test("without an open project the page leads to Projects", async () => {
  listNotesMock.mockResolvedValue({ state: "noProject" });

  renderPage();

  fireEvent.click(
    await screen.findByRole("button", { name: "Go to Projects" }),
  );
  expect(screen.getByTestId("location").textContent).toBe("/projects");
});

test("a failure is explained without raw error text", async () => {
  listNotesMock.mockRejectedValue(
    new CommandFailure("list_notes", { kind: "locked" }),
  );

  renderPage();

  const alert = await screen.findByRole("alert");
  expect(alert.textContent).toContain("Notes could not be listed");
  expect(alert.textContent).toContain("Another program is using this data.");
});

test("note addresses encode each part and decode back", () => {
  expect(noteHref("My Notes/Plan v2.md")).toBe(
    "/notes/My%20Notes/Plan%20v2.md",
  );
  expect(notePathOf("/notes/My%20Notes/Plan%20v2.md")).toBe(
    "My Notes/Plan v2.md",
  );
  expect(notePathOf("/notes")).toBeNull();
  expect(notePathOf("/notes/%E0%A4%A")).toBeNull();
});

test("the note list can be hidden and shown again, remembered", async () => {
  window.localStorage.clear();
  listNotesMock.mockResolvedValue(ready([note("a.md")]));
  renderPage();
  await screen.findByText("1 note");

  fireEvent.click(screen.getByRole("button", { name: "Hide note list" }));
  expect(
    screen.queryByRole("navigation", { name: "Notes in this project" }),
  ).toBeNull();
  expect(
    screen.getByText("Show the note list to choose a note."),
  ).toBeDefined();
  expect(window.localStorage.getItem("liurium.notes.listHidden")).toBe("true");

  fireEvent.click(screen.getByRole("button", { name: "Show note list" }));
  expect(tree()).toBeDefined();
  window.localStorage.clear();
});

test("the note list's width can be changed while it shows", async () => {
  window.localStorage.clear();
  listNotesMock.mockResolvedValue(ready([note("a.md")]));
  renderPage();
  await screen.findByText("1 note");
  const divider = screen.getByRole("separator", { name: "Note list width" });
  // The list is before the divider.
  fireEvent.keyDown(divider, { key: "ArrowRight" });
  expect(
    document
      .querySelector<HTMLElement>('[data-columns~="notes-list"]')
      ?.style.getPropertyValue("--width-notes-list"),
  ).toBe("296px");

  fireEvent.click(screen.getByRole("button", { name: "Hide note list" }));
  expect(screen.queryByRole("separator")).toBeNull();
  window.localStorage.clear();
});

test("the Trash button shows the count and opens the trash beside the note", async () => {
  window.localStorage.clear();
  listNotesMock.mockResolvedValue(ready([note("a.md")]));
  // Inside the app's main landmark, as in the shell, for axe.
  const { hook } = memoryLocation({ path: "/notes" });
  render(
    <Router hook={hook}>
      <main>
        <NotesPage />
      </main>
    </Router>,
  );
  const button = await screen.findByRole("button", { name: "Trash (1)" });
  expect(button.getAttribute("aria-pressed")).toBe("false");

  fireEvent.click(button);
  const panel = screen.getByRole("region", { name: "Trash" });
  expect(within(panel).getByText("old.md")).toBeDefined();
  expect(button.getAttribute("aria-pressed")).toBe("true");
  expect(screen.getByRole("separator", { name: "Trash width" })).toBeDefined();
  expect(await axeViolations()).toEqual([]);

  fireEvent.click(within(panel).getByRole("button", { name: "Close trash" }));
  expect(screen.queryByRole("region", { name: "Trash" })).toBeNull();
  expect(document.activeElement).toBe(button);
});
