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
  chatRoom,
  chatWrite,
  getCurrentProject,
  listNotes,
  type MeetingView,
  meetingView,
  type Post,
  type Task,
  taskBoard,
  taskDetail,
  trashedTasks,
  updateTask,
  waitAgentTasks,
  waitMeeting,
} from "../lib/ipc/commands";
import { CommandFailure } from "../lib/ipc/errors";
import { axeViolations } from "../test/axe";
import { NotificationProvider } from "../ui/Notifications";
import { clearSessionRequest, sessionRequest } from "./agents/sessionRequest";
import { TasksPage } from "./TasksPage";

// Agents outside Liurium change tasks while the board or a task is open (M5-014).

vi.mock("../lib/ipc/commands", () => ({
  chatRoom: vi.fn(),
  chatWrite: vi.fn(),
  createColumn: vi.fn(),
  createTask: vi.fn(),
  deleteColumn: vi.fn(),
  deleteTask: vi.fn(),
  getCurrentProject: vi.fn(),
  listNotes: vi.fn(),
  meetingView: vi.fn(),
  moveColumn: vi.fn(),
  moveTask: vi.fn(),
  renameColumn: vi.fn(),
  restoreTask: vi.fn(),
  taskBoard: vi.fn(),
  taskDetail: vi.fn(),
  trashedTasks: vi.fn(),
  trashTask: vi.fn(),
  updateTask: vi.fn(),
  waitAgentTasks: vi.fn(),
  waitMeeting: vi.fn(),
}));
vi.mock("./NotesPage", () => ({
  noteHref: (path: string) => `/notes/${path}`,
}));

/** The one task there is, as Rust would hold it. */
let stored: Task & { description: string };
let onBoard: boolean;
let wake: (count: number) => void;

const board = (): Board => ({
  columns: [{ id: "todo", name: "To do", tasks: onBoard ? [stored] : [] }],
});

const MEETING: Extract<MeetingView, { state: "ready" }> = {
  state: "ready",
  project: "p",
  name: "P",
  allowed: true,
  waking: false,
  wakePausedUntilMs: null,
  helper: "x",
  agents: [],
  revision: 1,
};

beforeEach(() => {
  onBoard = true;
  stored = {
    id: "1",
    title: "Dig",
    description: "Deep",
    hasDescription: true,
    priority: "none",
    due: null,
    tags: [],
    notes: [],
    createdMs: 0,
    updatedMs: 10,
    trashedMs: null,
  };
  vi.mocked(getCurrentProject).mockResolvedValue({
    state: "open",
    project: {
      id: "p",
      name: "P",
      folder: "C:\\P",
      readOnly: false,
      syncedBy: null,
    },
  });
  vi.mocked(listNotes).mockResolvedValue({ state: "noProject" });
  vi.mocked(trashedTasks).mockResolvedValue([]);
  vi.mocked(taskBoard).mockImplementation(() => Promise.resolve(board()));
  vi.mocked(taskDetail).mockImplementation(() => {
    const { description, ...task } = stored;
    return Promise.resolve({ task, column: "todo", description });
  });
  vi.mocked(updateTask).mockImplementation((_, seen, fields) => {
    if (seen !== stored.updatedMs) {
      return Promise.reject(
        new CommandFailure("update_task", { kind: "changed" }),
      );
    }
    stored = { ...stored, ...fields, updatedMs: stored.updatedMs + 1 };
    return Promise.resolve(board());
  });
  vi.mocked(waitAgentTasks).mockImplementation(
    () =>
      new Promise((resolve) => {
        wake = resolve;
      }),
  );
  vi.mocked(meetingView).mockResolvedValue({ ...MEETING, allowed: false });
  vi.mocked(waitMeeting).mockImplementation(() => new Promise(() => undefined));
  vi.mocked(chatRoom).mockResolvedValue({
    posts: [],
    earlier: false,
    changes: [],
    threads: [],
  });
});

afterEach(() => {
  vi.resetAllMocks();
});

const field = (name: string) =>
  screen.findByRole<HTMLInputElement>("textbox", { name });

let visited: string[] = [];
async function open() {
  const memory = memoryLocation({ path: "/tasks", record: true });
  visited = memory.history;
  render(
    <NotificationProvider>
      <Router hook={memory.hook}>
        <main>
          <TasksPage />
        </main>
      </Router>
    </NotificationProvider>,
  );
  fireEvent.click(await screen.findByRole("button", { name: /^Dig/ }));
  return field("Title");
}

let count = 0;
/** What an agent does to the task; the page only hears of it when `told`. */
async function agent(change: Partial<typeof stored>, told = true) {
  stored = { ...stored, ...change, updatedMs: stored.updatedMs + 5 };
  if (told) {
    count += 1;
    await act(async () => {
      wake(count);
      await Promise.resolve();
    });
  }
}

test("the board and an open task follow an agent's change", async () => {
  const title = await open();
  await agent({ title: "Dig deeper", description: "Two spades" });
  await waitFor(() => {
    expect(title.value).toBe("Dig deeper");
  });
  expect((await field("Description")).value).toBe("Two spades");
  expect(screen.getByRole("button", { name: /^Dig deeper/ })).toBeDefined();
  expect(screen.getByText("Changed by an agent just now.")).toBeDefined();
  expect(updateTask).not.toHaveBeenCalled();
  expect(trashedTasks).toHaveBeenCalledTimes(2);
});

test("what was typed and what an agent changed elsewhere both stay", async () => {
  const title = await open();
  fireEvent.change(title, { target: { value: "Mine" } });
  await agent({ description: "Theirs", priority: "high" }, false);

  await waitFor(() => {
    expect(stored.title).toBe("Mine");
  });
  expect(stored.description).toBe("Theirs");
  expect(stored.priority).toBe("high");
  expect((await field("Description")).value).toBe("Theirs");
  expect(
    vi
      .mocked(updateTask)
      .mock.calls.map(([, seen, fields]) => [seen, fields.description]),
  ).toEqual([
    [10, "Deep"],
    [15, "Theirs"],
  ]);
});

test("both changed the same field: the user's text stays and the panel says so", async () => {
  const title = await open();
  fireEvent.change(title, { target: { value: "Mine" } });
  await agent({ title: "Theirs" }, false);
  expect(
    await screen.findByText(
      "An agent changed this task too. What you typed was kept.",
    ),
  ).toBeDefined();
  await waitFor(() => {
    expect(stored.title).toBe("Mine");
  });
  expect(title.value).toBe("Mine");
});

test("a task that keeps being changed is given up on, not overwritten", async () => {
  const title = await open();
  vi.mocked(updateTask).mockImplementation(() => {
    stored = { ...stored, updatedMs: stored.updatedMs + 1 };
    return Promise.reject(
      new CommandFailure("update_task", { kind: "changed" }),
    );
  });
  fireEvent.change(title, { target: { value: "Mine" } });
  expect((await screen.findByRole("alert")).textContent).toBe(
    "Not saved. The task keeps being changed by others.",
  );
  expect(updateTask).toHaveBeenCalledTimes(3);
  expect(stored.title).toBe("Dig");
  expect(title.value).toBe("Mine");
});

test("typing on after a save is no conflict with oneself", async () => {
  const title = await open();
  fireEvent.change(title, { target: { value: "One" } });
  await waitFor(() => {
    expect(stored.title).toBe("One");
  });
  fireEvent.change(title, { target: { value: "One two" } });
  await waitFor(() => {
    expect(stored.title).toBe("One two");
  });
  expect(updateTask).toHaveBeenCalledTimes(2);
  expect(await screen.findByText("Saved")).toBeDefined();
});

test("a task an agent trashed closes its panel and the page says why", async () => {
  await open();
  onBoard = false;
  await agent({});
  expect((await screen.findByRole("alert")).textContent).toBe(
    "The task you had open is no longer on the board.",
  );
  expect(screen.queryByRole("textbox", { name: "Title" })).toBeNull();
});

test("without agents and posts a task's panel shows nothing about them", async () => {
  await open();
  await waitFor(() => {
    expect(chatRoom).toHaveBeenCalledWith("p", "1", null);
  });
  expect(screen.queryByRole("region", { name: "Thread" })).toBeNull();
});

test("a task's panel shows its thread and writes in it", async () => {
  vi.mocked(meetingView).mockResolvedValue(MEETING);
  const review: Post = {
    id: 1,
    atMs: 0,
    author: "agent",
    writer: "Codex",
    kind: "review",
    text: "Two points",
    task: { id: "1", title: "Dig" },
  };
  vi.mocked(chatRoom).mockResolvedValue({
    posts: [review],
    earlier: false,
    changes: [
      {
        id: 1,
        atMs: 1,
        agent: "Codex",
        what: "moved",
        task: "1",
        subject: "Dig",
        target: "Done",
        canRestore: false,
      },
    ],
    threads: [],
  });
  vi.mocked(chatWrite).mockResolvedValue({ ...review, id: 2, author: "you" });
  await open();
  const region = within(await screen.findByRole("region", { name: "Thread" }));
  expect(await region.findByText("Two points")).toBeDefined();
  expect(region.getByRole("log").textContent).toContain(
    "Codex moved this task to Done",
  );
  expect(await axeViolations()).toEqual([]);

  const text = await field("Write in this thread");
  fireEvent.change(text, { target: { value: "Do both" } });
  fireEvent.keyDown(text, { key: "Enter" });
  await waitFor(() => {
    expect(chatWrite).toHaveBeenCalledWith("p", "Do both", "1");
  });
  expect(updateTask).not.toHaveBeenCalled();
});

test("Start agent… takes the task's text along as it stands in the fields", async () => {
  clearSessionRequest();
  await open();
  fireEvent.change(await field("Description"), {
    target: { value: "Two spades deep" },
  });

  fireEvent.click(screen.getByRole("button", { name: "Start agent…" }));

  expect(sessionRequest()).toBe("Dig\n\nTwo spades deep");
  expect(visited[visited.length - 1]).toBe("/agents");
  clearSessionRequest();
});
