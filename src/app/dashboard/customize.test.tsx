import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { Circle } from "lucide-react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Router } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import {
  type DashboardLayoutView,
  getCurrentProject,
  getDashboardLayout,
  listNotes,
  listProjects,
  setDashboardLayout,
  waitNoteChanges,
  type WidgetPlace,
} from "../../lib/ipc/commands";
import { CommandFailure } from "../../lib/ipc/errors";
import { axeViolations } from "../../test/axe";
import { DashboardPage } from "../DashboardPage";
import { arrange, moved, toStored } from "./layout";
import type { WidgetDefinition } from "./widget";
import { dashboardWidgets } from "./widgets";

vi.mock("../../lib/ipc/commands", () => ({
  listNotes: vi.fn(),
  waitNoteChanges: vi.fn(),
  waitAgentTasks: vi.fn(() => new Promise(() => undefined)),
  checkNoteChanges: vi.fn(() => Promise.resolve()),
  getCurrentProject: vi.fn(),
  taskBoard: vi.fn(),
  listProjects: vi.fn(),
  openProject: vi.fn(),
  getDashboardLayout: vi.fn(),
  setDashboardLayout: vi.fn(),
}));

const getMock = vi.mocked(getDashboardLayout);
const setMock = vi.mocked(setDashboardLayout);

/** The order of this version, as a stored arrangement would name it. */
const IDS = ["recentNotes", "dueTasks", "tasksOverview", "recentProjects"];
const TITLES = [
  "Recently edited",
  "Overdue, today and the next 7 days",
  "Board",
  "Projects",
];

function view(widgets: WidgetPlace[], fellBack = false): DashboardLayoutView {
  return { layout: { widgets }, fellBack };
}

beforeEach(() => {
  // No project: every widget shows its own short note and loads nothing else.
  vi.mocked(listNotes).mockResolvedValue({ state: "noProject" });
  vi.mocked(getCurrentProject).mockResolvedValue({ state: "none" });
  vi.mocked(listProjects).mockResolvedValue([]);
  vi.mocked(waitNoteChanges).mockReturnValue(new Promise(() => undefined));
  getMock.mockReset().mockResolvedValue(view([]));
  setMock.mockReset().mockResolvedValue(undefined);
});

afterEach(() => {
  vi.restoreAllMocks();
});

async function renderPage() {
  const memory = memoryLocation({ path: "/" });
  render(
    <Router hook={memory.hook}>
      <main>
        <DashboardPage />
      </main>
    </Router>,
  );
  await waitFor(() => {
    expect(
      screen
        .getByRole("button", { name: "Customize" })
        .hasAttribute("disabled"),
    ).toBe(false);
  });
}

/** The widgets on the page, in their order. The open dialog hides the page from
 *  assistive technology, so hidden elements count. */
function shownIds(): (string | null)[] {
  return screen
    .queryAllByRole("region", { hidden: true })
    .map((each) => each.getAttribute("data-widget"));
}

async function openDialog(): Promise<HTMLElement> {
  fireEvent.click(screen.getByRole("button", { name: "Customize" }));
  return screen.findByRole("dialog", { name: "Customize dashboard" });
}

/** The rows of the dialog, by widget title, in their order. */
function rowTitles(dialog: HTMLElement): string[] {
  return within(dialog)
    .getAllByRole("checkbox")
    .map((box) => box.closest("label")?.textContent ?? "");
}

function stub(id: string): WidgetDefinition {
  return {
    id,
    title: id,
    icon: Circle,
    size: "normal",
    Body: () => null,
  };
}

// --- The arrangement, without a page -------------------------------------------

test("arrange puts stored widgets first in their order and adds new ones shown", () => {
  const widgets = ["a", "b", "c", "d"].map(stub);
  const placed = arrange(widgets, [
    { id: "c", shown: false },
    { id: "gone", shown: true },
    { id: "a", shown: true },
    { id: "c", shown: true },
  ]);
  expect(placed.map((each) => [each.widget.id, each.shown])).toEqual([
    ["c", false],
    ["a", true],
    ["b", true],
    ["d", true],
  ]);
  // Nothing stored: this version's order, all shown.
  expect(
    arrange(widgets, []).map((each) => [each.widget.id, each.shown]),
  ).toEqual([
    ["a", true],
    ["b", true],
    ["c", true],
    ["d", true],
  ]);
});

test("toStored keeps the ids this version does not know, after its own", () => {
  const widgets = ["a", "b"].map(stub);
  const stored = [
    { id: "newer", shown: false },
    { id: "b", shown: true },
  ];
  const placed = arrange(widgets, stored);
  expect(toStored(placed, stored)).toEqual([
    { id: "b", shown: true },
    { id: "a", shown: true },
    { id: "newer", shown: false },
  ]);
});

test("moved moves one item and leaves the list it was given as it was", () => {
  const list = ["a", "b", "c"];
  expect(moved(list, 0, 2)).toEqual(["b", "c", "a"]);
  expect(moved(list, 2, 1)).toEqual(["a", "c", "b"]);
  expect(list).toEqual(["a", "b", "c"]);
});

// --- The page -------------------------------------------------------------------

test("the page shows the stored arrangement and shows no widget before it loads", async () => {
  let answer: (value: DashboardLayoutView) => void = () => undefined;
  getMock.mockReturnValue(
    new Promise((resolve) => {
      answer = resolve;
    }),
  );
  const memory = memoryLocation({ path: "/" });
  render(
    <Router hook={memory.hook}>
      <DashboardPage />
    </Router>,
  );
  // While it loads: the header and the date, no widget, Customize not yet usable.
  expect(
    screen.getByRole("heading", { level: 1, name: "Dashboard" }),
  ).toBeDefined();
  expect(shownIds()).toEqual([]);
  expect(
    screen.getByRole("button", { name: "Customize" }).hasAttribute("disabled"),
  ).toBe(true);

  await act(async () => {
    answer(
      view([
        { id: "tasksOverview", shown: true },
        { id: "recentNotes", shown: false },
        { id: "recentProjects", shown: true },
      ]),
    );
    await Promise.resolve();
  });
  // Stored order first, the hidden one left out, the one not named added at the end.
  expect(shownIds()).toEqual(["tasksOverview", "recentProjects", "dueTasks"]);
  expect(setMock).not.toHaveBeenCalled();
});

test("with every widget hidden the page says how to bring them back", async () => {
  getMock.mockResolvedValue(view(IDS.map((id) => ({ id, shown: false }))));
  await renderPage();
  expect(shownIds()).toEqual([]);
  expect(
    screen.getByText("Every section is hidden. Customize brings them back."),
  ).toBeDefined();
});

test("a checkbox hides and shows a widget at once and saves the arrangement", async () => {
  await renderPage();
  const dialog = await openDialog();
  expect(rowTitles(dialog)).toEqual(TITLES);
  const board = within(dialog).getByRole<HTMLInputElement>("checkbox", {
    name: "Board",
  });
  expect(board.checked).toBe(true);

  fireEvent.click(board);
  expect(board.checked).toBe(false);
  expect(shownIds()).toEqual(["recentNotes", "dueTasks", "recentProjects"]);
  await waitFor(() => {
    expect(setMock).toHaveBeenCalledTimes(1);
  });
  expect(setMock).toHaveBeenLastCalledWith({
    widgets: [
      { id: "recentNotes", shown: true },
      { id: "dueTasks", shown: true },
      { id: "tasksOverview", shown: false },
      { id: "recentProjects", shown: true },
    ],
  });

  fireEvent.click(board);
  expect(shownIds()).toEqual(IDS);
  await waitFor(() => {
    expect(setMock).toHaveBeenCalledTimes(2);
  });
});

test("the arrows move a widget, keep focus on it and stop at the ends", async () => {
  await renderPage();
  const dialog = await openDialog();
  const up = within(dialog).getByRole("button", {
    name: "Move Recently edited up",
  });
  expect(up.hasAttribute("disabled")).toBe(true);
  expect(
    within(dialog)
      .getByRole("button", { name: "Move Projects down" })
      .hasAttribute("disabled"),
  ).toBe(true);

  fireEvent.click(
    within(dialog).getByRole("button", { name: "Move Board up" }),
  );
  expect(rowTitles(dialog)).toEqual([
    TITLES[0],
    TITLES[2],
    TITLES[1],
    TITLES[3],
  ]);
  expect(shownIds()).toEqual([IDS[0], IDS[2], IDS[1], IDS[3]]);
  // Focus stays on the same button, now in the moved row.
  expect(document.activeElement).toBe(
    within(dialog).getByRole("button", { name: "Move Board up" }),
  );

  // At the top its own arrow is disabled, so focus goes to the other one.
  fireEvent.click(
    within(dialog).getByRole("button", { name: "Move Board up" }),
  );
  expect(rowTitles(dialog)[0]).toBe("Board");
  expect(document.activeElement).toBe(
    within(dialog).getByRole("button", { name: "Move Board down" }),
  );

  fireEvent.click(
    within(dialog).getByRole("button", { name: "Move Recently edited down" }),
  );
  expect(rowTitles(dialog)).toEqual([
    TITLES[2],
    TITLES[1],
    TITLES[0],
    TITLES[3],
  ]);
  await waitFor(() => {
    expect(setMock).toHaveBeenCalledTimes(3);
  });
  expect(setMock).toHaveBeenLastCalledWith({
    widgets: [IDS[2], IDS[1], IDS[0], IDS[3]].map((id) => ({
      id,
      shown: true,
    })),
  });
});

test("Reset to default brings back this version's order with every widget shown", async () => {
  getMock.mockResolvedValue(
    view([
      { id: "recentProjects", shown: false },
      { id: "dueTasks", shown: true },
    ]),
  );
  await renderPage();
  expect(shownIds()).toEqual(["dueTasks", "recentNotes", "tasksOverview"]);
  const dialog = await openDialog();
  fireEvent.click(
    within(dialog).getByRole("button", { name: "Reset to default" }),
  );
  expect(shownIds()).toEqual(IDS);
  expect(rowTitles(dialog)).toEqual(TITLES);
  await waitFor(() => {
    expect(setMock).toHaveBeenLastCalledWith({
      widgets: IDS.map((id) => ({ id, shown: true })),
    });
  });

  fireEvent.click(within(dialog).getByRole("button", { name: "Done" }));
  await waitFor(() => {
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

test("a widget a newer version stored is kept when this version saves", async () => {
  getMock.mockResolvedValue(
    view([
      { id: "fromNewer", shown: true },
      { id: "dueTasks", shown: true },
    ]),
  );
  await renderPage();
  const dialog = await openDialog();
  expect(rowTitles(dialog)).not.toContain("fromNewer");
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Projects" }));
  await waitFor(() => {
    expect(setMock).toHaveBeenCalledTimes(1);
  });
  expect(setMock).toHaveBeenLastCalledWith({
    widgets: [
      { id: "dueTasks", shown: true },
      { id: "recentNotes", shown: true },
      { id: "tasksOverview", shown: true },
      { id: "recentProjects", shown: false },
      { id: "fromNewer", shown: true },
    ],
  });
});

test("a change that cannot be saved is taken back and says why", async () => {
  setMock.mockRejectedValueOnce(
    new CommandFailure("set_dashboard_layout", { kind: "readOnly" }),
  );
  await renderPage();
  const dialog = await openDialog();
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Board" }));
  expect(shownIds()).not.toContain("tasksOverview");

  const alert = await within(dialog).findByRole("alert");
  expect(alert.textContent).toContain(
    "The change could not be saved and was taken back.",
  );
  expect(shownIds()).toEqual(IDS);
  expect(
    within(dialog).getByRole<HTMLInputElement>("checkbox", { name: "Board" })
      .checked,
  ).toBe(true);

  // The next change that saves clears the message.
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Projects" }));
  expect(within(dialog).queryByRole("alert")).toBeNull();
  await waitFor(() => {
    expect(setMock).toHaveBeenCalledTimes(2);
  });
  expect(shownIds()).toEqual(IDS.slice(0, 3));
});

test("an unexpected failure never shows its text", async () => {
  setMock.mockRejectedValueOnce(new Error("secret layout text"));
  await renderPage();
  const dialog = await openDialog();
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Board" }));
  const alert = await within(dialog).findByRole("alert");
  expect(alert.textContent).not.toContain("secret layout text");
});

test("a failed save keeps a later change that is still being saved", async () => {
  let failFirst: (reason: unknown) => void = () => undefined;
  setMock
    .mockReturnValueOnce(
      new Promise((_, reject) => {
        failFirst = reject;
      }),
    )
    .mockResolvedValue(undefined);
  await renderPage();
  const dialog = await openDialog();
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Board" }));
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Projects" }));
  expect(shownIds()).toEqual(IDS.slice(0, 2));

  await act(async () => {
    failFirst(new CommandFailure("set_dashboard_layout", { kind: "locked" }));
    await Promise.resolve();
  });
  await waitFor(() => {
    expect(setMock).toHaveBeenCalledTimes(2);
  });
  // The second change holds the first too; it stays on the page and is saved.
  expect(shownIds()).toEqual(IDS.slice(0, 2));
  expect(setMock).toHaveBeenLastCalledWith({
    widgets: IDS.map((id, at) => ({ id, shown: at < 2 })),
  });
});

test("a stored arrangement that could not be read says the default shows", async () => {
  getMock.mockResolvedValue(view([], true));
  await renderPage();
  expect(shownIds()).toEqual(IDS);
  const dialog = await openDialog();
  expect(dialog.textContent).toContain(
    "The saved arrangement could not be read, so the default shows.",
  );
  // A change replaces it, and the note goes.
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "Board" }));
  await waitFor(() => {
    expect(dialog.textContent).not.toContain("could not be read");
  });
});

test("an arrangement that could not be loaded shows the default and says why", async () => {
  getMock.mockRejectedValue(
    new CommandFailure("get_dashboard_layout", { kind: "locked" }),
  );
  await renderPage();
  expect(shownIds()).toEqual(IDS);
  const dialog = await openDialog();
  expect(dialog.textContent).toContain(
    "The saved arrangement could not be loaded, so the default shows. Another program is using this data.",
  );
});

test("the open dialog has no accessibility violations", async () => {
  getMock.mockResolvedValue(view([{ id: "dueTasks", shown: false }]));
  await renderPage();
  await openDialog();
  expect(await axeViolations()).toEqual([]);
});

test("an arrow's tooltip in the open dialog has no accessibility violations", async () => {
  await renderPage();
  await openDialog();
  // Keyboard focus opens the tooltip at once, in a portal of its own (M4-011).
  act(() => {
    screen.getByRole("button", { name: "Move Projects up" }).focus();
  });
  await screen.findByText("Move Projects up", { ignore: "button" });
  expect(await axeViolations()).toEqual([]);
});

test("every widget of this version can be arranged", () => {
  expect(dashboardWidgets.map((each) => each.id)).toEqual(IDS);
  expect(dashboardWidgets.map((each) => each.title)).toEqual(TITLES);
  // Ids pass the check in Rust: 1 to 40 ASCII letters and digits.
  for (const each of dashboardWidgets) {
    expect(each.id).toMatch(/^[A-Za-z0-9]{1,40}$/);
  }
});
