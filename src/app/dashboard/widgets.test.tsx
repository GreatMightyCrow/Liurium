import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Router } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import {
  type Board,
  getCurrentProject,
  getDashboardLayout,
  listNotes,
  listProjects,
  openProject,
  type ProjectEntry,
  type Task,
  taskBoard,
  waitNoteChanges,
} from "../../lib/ipc/commands";
import { CommandFailure } from "../../lib/ipc/errors";
import { axeViolations } from "../../test/axe";
import { DashboardBody, DashboardPage } from "../DashboardPage";
import { useSearchRequest } from "../notes/searchRequest";
import { dueLabel } from "../tasks/board";
import { takeTaskRequest } from "../tasks/taskRequest";
import {
  addDays,
  dayCounts,
  daysBetween,
  DUE_TASKS,
  DueTasks,
  dueTasks,
  whenDue,
} from "./DueTasks";
import { RECENT_PROJECTS, RecentProjects } from "./RecentProjects";
import { SearchField } from "./SearchField";
import { TasksOverview } from "./TasksOverview";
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

const currentMock = vi.mocked(getCurrentProject);
const boardMock = vi.mocked(taskBoard);
const projectsMock = vi.mocked(listProjects);
const openMock = vi.mocked(openProject);

const info = {
  id: "p1",
  name: "Garden",
  folder: "D:\\Notes\\Garden",
  readOnly: false,
  syncedBy: null,
};

/** 2026-11-11, noon on this computer's calendar. */
const NOW = new Date(2026, 10, 11, 12, 0);
const TODAY = "2026-11-11";

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(NOW);
  takeTaskRequest();
  vi.mocked(waitNoteChanges)
    .mockReset()
    .mockReturnValue(new Promise(() => undefined));
  vi.mocked(listNotes).mockReset().mockResolvedValue({ state: "noProject" });
  currentMock.mockReset().mockResolvedValue({ state: "open", project: info });
  boardMock.mockReset();
  projectsMock.mockReset();
  openMock.mockReset();
  vi.mocked(getDashboardLayout).mockResolvedValue({
    layout: { widgets: [] },
    fellBack: false,
  });
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

function only(id: string): WidgetDefinition[] {
  return dashboardWidgets.filter((each) => each.id === id);
}

function renderWidgets(widgets: readonly WidgetDefinition[]) {
  const memory = memoryLocation({ path: "/", record: true });
  render(
    <Router hook={memory.hook}>
      <DashboardBody widgets={widgets} dayLine={false} />
    </Router>,
  );
  return memory;
}

function last(memory: { history: string[] }): string {
  return memory.history[memory.history.length - 1];
}

function task(id: string, fields: Partial<Task> = {}): Task {
  return {
    id,
    title: id,
    hasDescription: false,
    priority: "none",
    due: null,
    tags: [],
    notes: [],
    createdMs: 0,
    updatedMs: 0,
    trashedMs: null,
    ...fields,
  };
}

function board(...columns: [string, Task[]][]): Board {
  return {
    columns: columns.map(([name, tasks]) => ({
      id: name.toLowerCase(),
      name,
      tasks,
    })),
  };
}

// --- Due tasks -------------------------------------------------------------

const DUE = "Overdue, today and the next 7 days";

test("the registry uses the widget bodies of this ticket", () => {
  expect(only("dueTasks")[0].Body).toBe(DueTasks);
  expect(only("tasksOverview")[0].Body).toBe(TasksOverview);
  expect(only("recentProjects")[0].Body).toBe(RecentProjects);
});

test("addDays counts calendar days across months and years", () => {
  expect(addDays("2026-11-11", 7)).toBe("2026-11-18");
  expect(addDays("2026-11-28", 7)).toBe("2026-12-05");
  expect(addDays("2026-12-29", 7)).toBe("2027-01-05");
});

test("dueTasks: overdue first, then by date and priority; the last column and later dates stay out", () => {
  const due = board(
    [
      "To do",
      [
        task("Later", { due: "2026-11-19" }),
        task("Week end", { due: "2026-11-18" }),
        task("Today low", { due: TODAY, priority: "low" }),
        task("No date"),
      ],
    ],
    [
      "Doing",
      [
        task("Today high", { due: TODAY, priority: "high" }),
        task("Overdue", { due: "2026-11-01" }),
      ],
    ],
    ["Done", [task("Finished", { due: "2026-11-02" })]],
  );
  const { shown, more } = dueTasks(due, TODAY);
  expect(shown.map((each) => [each.task.id, each.column])).toEqual([
    ["Overdue", "Doing"],
    ["Today high", "Doing"],
    ["Today low", "To do"],
    ["Week end", "To do"],
  ]);
  expect(more).toBe(0);
});

test("whenDue says how late, today, or the date; daysBetween counts across months", () => {
  expect(daysBetween("2026-11-30", "2026-12-02")).toBe(2);
  expect(daysBetween("2026-12-31", "2027-01-01")).toBe(1);
  expect(whenDue("2026-11-10", TODAY)).toBe("1 day overdue");
  expect(whenDue("2026-10-11", TODAY)).toBe("31 days overdue");
  expect(whenDue(TODAY, TODAY)).toBe("Today");
  expect(whenDue("2026-11-14", TODAY)).toBe(dueLabel("2026-11-14"));
});

test("dayCounts counts today's and late open tasks, not finished or later ones", () => {
  const counted = board(
    [
      "To do",
      [
        task("Today", { due: TODAY }),
        task("Late", { due: "2026-11-01" }),
        task("Later", { due: "2026-11-12" }),
        task("No date"),
      ],
    ],
    ["Doing", [task("Late too", { due: "2026-11-10" })]],
    ["Done", [task("Finished", { due: TODAY })]],
  );
  expect(dayCounts(counted, TODAY)).toEqual({ dueToday: 1, overdue: 2 });
  // One column: nothing is finished.
  expect(
    dayCounts(board(["Only", [task("Today", { due: TODAY })]]), TODAY),
  ).toEqual({ dueToday: 1, overdue: 0 });
});

test("dueTasks stops at the count and says how many more; one column counts as open", () => {
  const many = Array.from({ length: DUE_TASKS + 3 }, (_, at) =>
    task(`Task ${String(at)}`, { due: TODAY }),
  );
  const { shown, more } = dueTasks(board(["Only", many]), TODAY);
  expect(shown).toHaveLength(DUE_TASKS);
  expect(more).toBe(3);
});

test("due tasks shows when each is due, its priority and column, and opens it on the board", async () => {
  boardMock.mockResolvedValue(
    board(
      [
        "To do",
        [
          task("Water the beds", { due: TODAY }),
          task("Order seeds", { due: "2026-11-14", priority: "high" }),
        ],
      ],
      ["Doing", [task("Fix the fence", { due: "2026-11-09" })]],
      ["Done", []],
    ),
  );
  const memory = renderWidgets(only("dueTasks"));
  const due = screen.getByRole("region", { name: DUE });
  expect(within(due).getByRole("status").textContent).toBe("Loading tasks…");

  const items = await within(due).findAllByRole("button");
  expect(items.map((each) => each.textContent)).toEqual([
    "Fix the fence",
    "Water the beds",
    "Order seeds",
  ]);
  const head = within(due).getAllByRole("columnheader");
  expect(head.map((each) => each.textContent)).toEqual([
    "Task",
    "Due",
    "Priority",
    "Column",
  ]);
  const rows = within(due).getAllByRole("row").slice(1);
  expect(
    rows.map((row) =>
      within(row)
        .getAllByRole("cell")
        .map((cell) => cell.textContent),
    ),
  ).toEqual([
    ["Fix the fence", "2 days overdue", "", "Doing"],
    ["Water the beds", "Today", "", "To do"],
    ["Order seeds", dueLabel("2026-11-14"), "High", "To do"],
  ]);
  // Late and today's rows are marked for their look; the words say it too.
  expect(rows.map((row) => row.getAttribute("data-due"))).toEqual([
    "overdue",
    "today",
    null,
  ]);
  // A task after the first column is under way.
  expect(items[0].querySelector("[data-started]")).not.toBeNull();
  expect(items[1].querySelector("[data-started]")).toBeNull();
  expect(within(due).queryByRole("link")).toBeNull();

  fireEvent.click(items[2]);
  expect(last(memory)).toBe("/tasks");
  expect(takeTaskRequest()).toBe("Order seeds");
});

test("due tasks links to the board for the rest, and says when nothing is due", async () => {
  const many = Array.from({ length: DUE_TASKS + 2 }, (_, at) =>
    task(`Task ${String(at)}`, { due: TODAY }),
  );
  boardMock.mockResolvedValueOnce(board(["To do", many], ["Done", []]));
  const memory = renderWidgets(only("dueTasks"));
  const due = screen.getByRole("region", { name: DUE });
  const more = await within(due).findByRole("link", {
    name: "And 2 more on the board",
  });
  fireEvent.click(more);
  expect(last(memory)).toBe("/tasks");
});

test("due tasks with nothing due says so", async () => {
  boardMock.mockResolvedValue(
    board(["To do", [task("Someday")]], ["Done", []]),
  );
  renderWidgets(only("dueTasks"));
  expect(
    await screen.findByText("Nothing is due in the next 7 days."),
  ).toBeDefined();
});

test("task widgets without an open project lead to the projects", async () => {
  currentMock.mockResolvedValue({ state: "none" });
  const memory = renderWidgets([...only("dueTasks"), ...only("tasksOverview")]);
  const texts = await screen.findAllByText(
    "No project is open. Open one to see its tasks here.",
  );
  expect(texts).toHaveLength(2);
  expect(boardMock).not.toHaveBeenCalled();
  fireEvent.click(
    within(screen.getByRole("region", { name: DUE })).getByRole("button", {
      name: "Go to Projects",
    }),
  );
  expect(last(memory)).toBe("/projects");
});

test("a project that cannot be reached, or a failed board, shows the widget's own error", async () => {
  currentMock.mockResolvedValueOnce({
    state: "unavailable",
    id: "p1",
    name: "Garden",
    error: { kind: "locked" },
  });
  boardMock.mockRejectedValueOnce(new Error("secret task text"));
  renderWidgets([...only("dueTasks"), ...only("tasksOverview")]);
  const due = await within(
    screen.getByRole("region", { name: DUE }),
  ).findByRole("alert");
  expect(due.textContent).toContain(
    "Tasks could not be loaded. Another program is using this data.",
  );
  const overview = await within(
    screen.getByRole("region", { name: "Board" }),
  ).findByRole("alert");
  expect(overview.textContent).toContain("Tasks could not be loaded.");
  expect(overview.textContent).not.toContain("secret task text");

  boardMock.mockResolvedValue(board(["To do", [task("Back")]]));
  fireEvent.click(within(overview).getByRole("button", { name: "Try again" }));
  await within(screen.getByRole("region", { name: "Board" })).findByText(
    "To do",
  );
});

// --- Tasks overview ----------------------------------------------------------

test("tasks overview counts the tasks of each column and leads to the board", async () => {
  boardMock.mockResolvedValue(
    board(
      ["To do", [task("a"), task("b")]],
      ["Doing", []],
      ["Done", [task("c")]],
    ),
  );
  const memory = renderWidgets(only("tasksOverview"));
  const overview = screen.getByRole("region", { name: "Board" });
  await within(overview).findByText("To do");
  const rows = Array.from(overview.querySelectorAll("dl > div")).map((row) => [
    row.querySelector("dt")?.textContent,
    row.querySelector("dd")?.textContent,
  ]);
  expect(rows).toEqual([
    ["To do", "2"],
    ["Doing", "0"],
    ["Done", "1"],
  ]);
  // The bar draws the same numbers, hidden from screen readers; an empty column
  // has no part of it.
  const bar = overview.querySelector(
    "[aria-hidden='true'] > [data-stage]",
  )?.parentElement;
  expect(
    Array.from(bar?.children ?? []).map((part) => [
      part.getAttribute("data-stage"),
      (part as HTMLElement).style.flexGrow,
    ]),
  ).toEqual([
    ["first", "2"],
    ["last", "1"],
  ]);
  fireEvent.click(
    within(overview).getByRole("link", { name: "Open the board" }),
  );
  expect(last(memory)).toBe("/tasks");
});

test("tasks overview says when the project has no tasks", async () => {
  boardMock.mockResolvedValue(board(["To do", []], ["Done", []]));
  renderWidgets(only("tasksOverview"));
  expect(
    await screen.findByText("This project has no tasks yet."),
  ).toBeDefined();
  expect(screen.getByRole("link", { name: "Open the board" })).toBeDefined();
});

// --- Projects ----------------------------------------------------------------

function project(
  id: string,
  status: ProjectEntry["status"] = "available",
): ProjectEntry {
  return {
    id,
    name: `Project ${id}`,
    folder: `D:\\Work\\${id}`,
    lastOpenedAt: "2026-11-10T09:00:00Z",
    status,
  };
}

test("projects lists the last opened, marks the open one, and links the rest", async () => {
  projectsMock.mockResolvedValue([
    project("1", "open"),
    project("2"),
    project("3", "missing"),
    project("4"),
    project("5"),
    project("6"),
    project("7"),
  ]);
  const memory = renderWidgets(only("recentProjects"));
  const widget = screen.getByRole("region", { name: "Projects" });
  await within(widget).findByText("Project 1");

  expect(within(widget).getAllByRole("listitem")).toHaveLength(RECENT_PROJECTS);
  expect(within(widget).queryByText("Project 4")).toBeNull();
  // The open project is no button; it says it is open.
  expect(
    within(widget).queryByRole("button", { name: /Project 1/ }),
  ).toBeNull();
  expect(within(widget).getByText("Open now").parentElement?.textContent).toBe(
    "Project 1D:\\Work\\1Open now",
  );
  expect(
    within(widget).getByRole("button", { name: /Project 2/ }).textContent,
  ).toBe("Project 2D:\\Work\\2");

  const missing = within(widget).getByRole("link", { name: /Project 3/ });
  expect(missing.textContent).toContain("Folder not found");
  fireEvent.click(missing);
  expect(last(memory)).toBe("/projects");

  fireEvent.click(within(widget).getByRole("link", { name: "All 7 projects" }));
  expect(last(memory)).toBe("/projects");
});

test("opening another project makes every widget load again", async () => {
  projectsMock.mockResolvedValue([project("1", "open"), project("2")]);
  boardMock.mockResolvedValue(board(["To do", [task("a")]]));
  openMock.mockResolvedValue({ ...info, id: "2" });
  renderWidgets([...only("recentProjects"), ...only("tasksOverview")]);
  const widget = screen.getByRole("region", { name: "Projects" });
  const button = await within(widget).findByRole("button", {
    name: /Project 2/,
  });
  await screen.findByText("To do");
  expect(boardMock).toHaveBeenCalledTimes(1);

  fireEvent.click(button);
  expect(openMock).toHaveBeenCalledWith("2");
  expect(button.hasAttribute("disabled")).toBe(true);
  await waitFor(() => {
    expect(boardMock).toHaveBeenCalledTimes(2);
  });
  expect(projectsMock).toHaveBeenCalledTimes(2);
});

test("a project in a sync folder opens on the Projects page, where its warning shows", async () => {
  projectsMock.mockResolvedValue([project("2")]);
  openMock.mockResolvedValue({ ...info, id: "2", syncedBy: "oneDrive" });
  const memory = renderWidgets(only("recentProjects"));
  fireEvent.click(await screen.findByRole("button", { name: /Project 2/ }));
  await waitFor(() => {
    expect(last(memory)).toBe("/projects");
  });
});

test("a project that cannot be opened says so in the widget and the list stays", async () => {
  projectsMock.mockResolvedValue([project("1", "open"), project("2")]);
  openMock.mockRejectedValue(
    new CommandFailure("open_project", { kind: "locked" }),
  );
  renderWidgets(only("recentProjects"));
  const widget = screen.getByRole("region", { name: "Projects" });
  fireEvent.click(
    await within(widget).findByRole("button", { name: /Project 2/ }),
  );
  const alert = await within(widget).findByRole("alert");
  expect(alert.textContent).toBe(
    "“Project 2” could not be opened. Another program is using this data. Close it and try again.",
  );
  expect(
    within(widget).getByRole("button", { name: /Project 2/ }),
  ).toBeDefined();
});

test("with no projects yet, the widget leads to the Projects page", async () => {
  projectsMock.mockResolvedValue([]);
  const memory = renderWidgets(only("recentProjects"));
  expect(await screen.findByText("No projects yet.")).toBeDefined();
  fireEvent.click(screen.getByRole("button", { name: "Go to Projects" }));
  expect(last(memory)).toBe("/projects");
});

test("projects that cannot be listed show the widget's own error", async () => {
  projectsMock.mockRejectedValue(
    new CommandFailure("list_projects", { kind: "locked" }),
  );
  renderWidgets(only("recentProjects"));
  const alert = await screen.findByRole("alert");
  expect(alert.textContent).toContain("Projects could not be listed.");
});

// --- Search ------------------------------------------------------------------

function Listener({ onOpen }: { onOpen: (term: string | null) => void }) {
  useSearchRequest(onOpen);
  return null;
}

test("the search field hands its words to the Search tab of the Notes page", () => {
  const memory = memoryLocation({ path: "/", record: true });
  render(
    <Router hook={memory.hook}>
      <SearchField />
    </Router>,
  );
  const form = screen.getByRole("search");
  const field = within(form).getByRole("searchbox", { name: "Search notes" });

  // Nothing typed: nothing happens.
  fireEvent.change(field, { target: { value: "   " } });
  fireEvent.submit(field);
  expect(memory.history).toEqual(["/"]);

  fireEvent.change(field, { target: { value: "  garden plan " } });
  fireEvent.submit(field);
  expect(last(memory)).toBe("/notes");

  const onOpen = vi.fn();
  act(() => {
    render(<Listener onOpen={onOpen} />);
  });
  expect(onOpen).toHaveBeenCalledWith("garden plan");
});

// --- The whole page ----------------------------------------------------------

test("the whole dashboard with data has no axe findings", async () => {
  boardMock.mockResolvedValue(
    board(
      ["To do", [task("Order seeds", { due: "2026-11-09", priority: "high" })]],
      ["Done", [task("c")]],
    ),
  );
  projectsMock.mockResolvedValue([project("1", "open"), project("2")]);
  vi.mocked(listNotes).mockResolvedValue({
    state: "ready",
    notes: [{ path: "Ideas/Plan.md", size: 1, modifiedMs: 0, link: "Plan" }],
    skipped: {
      linksOutside: 0,
      brokenLinks: 0,
      badNames: 0,
      unreadable: 0,
      tooDeep: 0,
      depthLimit: 64,
    },
    truncated: false,
    noteLimit: 100000,
    emptyFolders: [],
  });
  const memory = memoryLocation({ path: "/" });
  render(
    <Router hook={memory.hook}>
      <main>
        <DashboardPage />
      </main>
    </Router>,
  );
  await screen.findByRole("button", { name: /Order seeds/ });
  await screen.findByRole("link", { name: /Plan\.md/ });
  await screen.findByRole("button", { name: /Project 2/ });
  await screen.findByText("Done");
  await screen.findByText("1 task overdue");
  expect(await axeViolations()).toEqual([]);
});

// --- The day line --------------------------------------------------------------

function renderDayLine() {
  const memory = memoryLocation({ path: "/" });
  render(
    <Router hook={memory.hook}>
      <DashboardBody widgets={null} />
    </Router>,
  );
}

const longDate = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  day: "numeric",
  month: "long",
}).format(NOW);

test.each([
  [[task("a", { due: TODAY })], "1 task due today in Garden", null],
  [
    [task("a", { due: TODAY }), task("b", { due: TODAY })],
    "2 tasks due today in Garden",
    null,
  ],
  [
    [task("a", { due: "2026-11-01" })],
    "1 task overdue in Garden",
    "1 task overdue",
  ],
  [
    [
      task("a", { due: TODAY }),
      task("b", { due: "2026-11-01" }),
      task("c", { due: "2026-11-10" }),
    ],
    "1 task due today and 2 overdue in Garden",
    "2 overdue",
  ],
  [[task("a", { due: "2026-11-12" })], "Nothing is due today in Garden", null],
])(
  "the day line shows the date and what is due: %#",
  async (tasks, line, late) => {
    boardMock.mockResolvedValue(board(["To do", tasks], ["Done", []]));
    renderDayLine();
    const time = screen.getByText(longDate);
    expect(time.tagName).toBe("TIME");
    expect(time.getAttribute("dateTime")).toBe(TODAY);
    const summary = await screen.findByText(
      (_, element) => element?.tagName === "P" && element.textContent === line,
    );
    expect(summary.querySelector("strong")?.textContent ?? null).toBe(late);
  },
);

test("the day line without a project says so, and while loading or failed shows only the date", async () => {
  currentMock.mockResolvedValueOnce({ state: "none" });
  renderDayLine();
  expect(await screen.findByText("No project is open")).toBeDefined();
  expect(boardMock).not.toHaveBeenCalled();
});

test("a failed board leaves the day line with only the date", async () => {
  boardMock.mockRejectedValue(new Error("secret task text"));
  renderDayLine();
  await waitFor(() => {
    expect(boardMock).toHaveBeenCalled();
  });
  await act(async () => {
    await Promise.resolve();
  });
  expect(screen.getByText(longDate)).toBeDefined();
  expect(document.body.textContent).not.toContain("secret task text");
  expect(document.body.textContent).not.toContain("Garden");
});
