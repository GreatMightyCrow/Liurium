import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { Router } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import {
  type AgentChange,
  allowAgents,
  allowWaking,
  chatRoom,
  type ChatRoom,
  chatWrite,
  getCurrentProject,
  type MeetingAgent,
  type MeetingView,
  meetingView,
  type Post,
  restoreNote,
  sessionList,
  type Thread,
  waitMeeting,
  waitSessions,
} from "../lib/ipc/commands";
import { CommandFailure } from "../lib/ipc/errors";
import { axeViolations } from "../test/axe";
import { NotificationProvider } from "../ui/Notifications";
import { AgentsPage } from "./AgentsPage";
import { takeTaskRequest } from "./tasks/taskRequest";

vi.mock("../lib/ipc/commands", () => ({
  allowAgents: vi.fn(),
  allowWaking: vi.fn(),
  chatRoom: vi.fn(),
  chatWrite: vi.fn(),
  getCurrentProject: vi.fn(),
  meetingView: vi.fn(),
  restoreNote: vi.fn(),
  sessionList: vi.fn(),
  waitMeeting: vi.fn(),
  waitSessions: vi.fn(),
}));

type Ready = Extract<MeetingView, { state: "ready" }>;

const READY: Ready = {
  state: "ready",
  project: "p1",
  name: "Garden",
  allowed: true,
  waking: false,
  wakePausedUntilMs: null,
  helper: "C:\\Apps\\liurium.exe",
  agents: [],
  revision: 1,
};

const CODEX: MeetingAgent = {
  id: 1,
  name: "Codex",
  version: "0.167.0",
  sinceMs: Date.now() - 5 * 60000,
  lastTool: null,
  lastMs: null,
  task: null,
  activity: null,
  wakeable: false,
};

const EMPTY: ChatRoom = {
  posts: [],
  earlier: false,
  changes: [],
  threads: [],
};
const DIG = { id: "t1", title: "Dig" };
/** One time for all test data: the chat sorts by time, so a millisecond passing between
 *  two calls would change the order. */
const NOW = Date.now();

function post(id: number, more: Partial<Post> = {}): Post {
  return {
    id,
    atMs: NOW,
    author: "agent",
    writer: "Codex",
    kind: "comment",
    text: `Post ${String(id)}`,
    task: null,
    ...more,
  };
}

function change(id: number, more: Partial<AgentChange> = {}): AgentChange {
  return {
    id,
    atMs: NOW,
    agent: "Codex",
    what: "moved",
    task: "t1",
    subject: "Dig",
    target: "Done",
    canRestore: false,
    ...more,
  };
}

function thread(more: Partial<Thread> = {}): Thread {
  return {
    task: DIG,
    column: "Doing",
    inTrash: false,
    agents: ["Codex"],
    posts: 2,
    startedMs: NOW,
    lastMs: NOW,
    ...more,
  };
}

/** Answers for the chat and, with a task, for its thread. */
function rooms(chat: Partial<ChatRoom>, ofTask: Partial<ChatRoom> = {}) {
  vi.mocked(chatRoom).mockImplementation((_, task) =>
    Promise.resolve({ ...EMPTY, ...(task === null ? chat : ofTask) }),
  );
}

const never = () => new Promise<never>(() => {});

/** Makes the page look again, as Rust does when something changed. */
let wake: (revision: number) => void = () => {};

beforeEach(() => {
  vi.mocked(meetingView).mockResolvedValue(READY);
  // Sessions have tests of their own (AgentsPage.sessions.test.tsx).
  vi.mocked(getCurrentProject).mockResolvedValue({ state: "none" });
  vi.mocked(sessionList).mockResolvedValue({ sessions: [], revision: 0 });
  vi.mocked(waitSessions).mockReturnValue(new Promise(() => undefined));
  vi.mocked(waitMeeting).mockImplementation(
    () =>
      new Promise((resolve) => {
        wake = resolve;
      }),
  );
  vi.mocked(allowAgents).mockResolvedValue();
  vi.mocked(chatRoom).mockResolvedValue(EMPTY);
  vi.mocked(chatWrite).mockImplementation((_, text) =>
    Promise.resolve(post(99, { author: "you", writer: "", text })),
  );
});

afterEach(() => {
  vi.resetAllMocks();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

function open() {
  const memory = memoryLocation({ path: "/agents", record: true });
  const view = render(
    <Router hook={memory.hook}>
      <NotificationProvider>
        <main>
          <AgentsPage />
        </main>
      </NotificationProvider>
    </Router>,
  );
  return { memory, view };
}

async function changed(view: Partial<Ready>, revision: number) {
  vi.mocked(meetingView).mockResolvedValue({ ...READY, ...view, revision });
  await act(async () => {
    wake(revision);
    await Promise.resolve();
  });
}

const theSwitch = () =>
  screen.findByRole("switch", { name: "Agents may work with Garden" });
const field = () =>
  screen.findByRole<HTMLTextAreaElement>("textbox", {
    name: "Write to everyone",
  });
const texts = () =>
  screen
    .getAllByRole("article")
    .map((one) => one.querySelector("p")?.textContent);

test("switched off without posts, the page says what the switch allows", async () => {
  vi.mocked(meetingView).mockResolvedValue({ ...READY, allowed: false });
  open();

  const control = await theSwitch();
  expect(control.getAttribute("aria-checked")).toBe("false");
  expect(await screen.findByText(/goes to the AI service/)).toBeDefined();
  const meaning = document.getElementById(
    control.getAttribute("aria-describedby") ?? "",
  );
  expect(meaning?.textContent).toContain("never delete a task for good");
  expect(meaning?.textContent).toContain("add, change and move notes");
  expect(screen.queryByRole("textbox")).toBeNull();
  expect(screen.queryByRole("button", { name: "Connect an agent" })).toBeNull();
  expect(await axeViolations()).toEqual([]);
});

test("switched off, earlier posts stay readable but nothing can be sent", async () => {
  vi.mocked(meetingView).mockResolvedValue({ ...READY, allowed: false });
  vi.mocked(chatRoom).mockResolvedValue({
    ...EMPTY,
    posts: [post(1)],
    changes: [change(1)],
  });
  open();
  expect(await screen.findByText("Post 1")).toBeDefined();
  expect(screen.getByRole("log").textContent).toContain(
    "Codex moved Dig to Done",
  );
  expect(screen.getByRole("region", { name: "Threads" })).toBeDefined();
  expect(screen.queryByRole("region", { name: "Here now" })).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull();
});

test("switching on names the shown project and opens the conversation", async () => {
  vi.mocked(meetingView)
    .mockResolvedValueOnce({ ...READY, allowed: false })
    .mockResolvedValue(READY);
  open();

  fireEvent.click(await theSwitch());
  expect(allowAgents).toHaveBeenCalledWith("p1", true);
  expect(await field()).toBeDefined();
  expect((await theSwitch()).getAttribute("aria-checked")).toBe("true");
  expect(screen.getByText(/No agent is connected/)).toBeDefined();
  expect(screen.getByText("Nothing written yet")).toBeDefined();
  expect(await axeViolations()).toEqual([]);
});

test("an older answer that arrives late does not undo the switch", async () => {
  open();
  const control = await theSwitch();
  let late: (view: MeetingView) => void = () => {};
  vi.mocked(meetingView)
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          late = resolve;
        }),
    )
    .mockResolvedValue({ ...READY, allowed: false });
  await waitFor(() => {
    expect(waitMeeting).toHaveBeenCalledTimes(1);
  });
  wake(2);
  await waitFor(() => {
    expect(meetingView).toHaveBeenCalledTimes(2);
  });

  fireEvent.click(control);
  await waitFor(() => {
    expect(control.getAttribute("aria-checked")).toBe("false");
  });
  await act(async () => {
    late(READY);
    await Promise.resolve();
  });
  expect(control.getAttribute("aria-checked")).toBe("false");
});

test("a switch that could not be changed says so and shows the real state", async () => {
  vi.mocked(allowAgents).mockRejectedValue(
    new CommandFailure("allow_agents", { kind: "otherProject" }),
  );
  open();

  fireEvent.click(await theSwitch());
  expect(allowAgents).toHaveBeenCalledWith("p1", false);
  expect((await screen.findByRole("alert")).textContent).toContain(
    "The switch was not changed.",
  );
  expect(meetingView).toHaveBeenCalledTimes(2);
  expect((await theSwitch()).getAttribute("aria-checked")).toBe("true");
});

test("each connected agent shows with its task, its own words and what it did", async () => {
  open();
  await screen.findByText(/No agent is connected/);
  expect(waitMeeting).toHaveBeenLastCalledWith(1);

  const now = Date.now();
  await changed(
    {
      agents: [
        {
          ...CODEX,
          lastTool: "change_task",
          lastMs: now,
          task: DIG,
          activity: "Digging deeper",
        },
        {
          ...CODEX,
          id: 2,
          name: "Codex 2",
          lastTool: "odd_tool",
          lastMs: now - 2 * 60000,
        },
        { ...CODEX, id: 3, name: "Claude Code" },
      ],
    },
    2,
  );
  const list = within(screen.getByRole("region", { name: "Here now" }));
  const rows = list.getAllByRole("listitem").map((row) => row.textContent);
  expect(rows).toEqual([
    "CXCodex this minuteDigDigging deeper",
    "C2Codex 2 2 minutes agoodd_tool",
    "CCClaude Code 5 minutes agoConnected",
  ]);
  expect(await axeViolations()).toEqual([]);

  // Its task leads to the thread about it.
  fireEvent.click(list.getByRole("button", { name: "Dig" }));
  expect(await screen.findByRole("region", { name: "Dig" })).toBeDefined();
  expect(chatRoom).toHaveBeenLastCalledWith("p1", "t1", null);
});

test("every post says who wrote it and what it is", async () => {
  rooms({
    posts: [
      post(1, { writer: "Claude Code", kind: "handover" }),
      post(2, { kind: "review", text: "<b>Two</b>\npoints" }),
      post(3, { author: "you", writer: "" }),
      post(4, { author: "otherUser", writer: "" }),
    ],
  });
  open();
  const posts = within(
    await screen.findByRole("log", { name: "Chat" }),
  ).getAllByRole("article");
  expect(posts[0].textContent).toMatch(/^CCClaude Code.*HandoverPost 1$/);
  expect(posts[1].textContent).toMatch(/^CXCodex.*Review<b>/);
  // Without a name to the eye, as it stands at the user's own side.
  expect(posts[2].getAttribute("aria-label")).toBe("You");
  expect(posts[3].textContent).toMatch(/^\?Another user, unconfirmed/);
  // Only a post this computer knows as the user's own looks like one.
  expect(posts.map((one) => one.dataset.author)).toEqual([
    "agent",
    "agent",
    "you",
    "otherUser",
  ]);
  // Plain text, whatever an agent writes.
  expect(posts[1].querySelector("b")).toBeNull();
  expect(posts[1].querySelector("p")?.textContent).toBe("<b>Two</b>\npoints");
  expect(await axeViolations()).toEqual([]);
});

test("what agents changed stands in the chat in words", async () => {
  rooms({
    changes: [
      change(5, { what: "columnRenamed", subject: "Doing", target: "Busy" }),
      change(4, { what: "trashed", target: null }),
      change(3, { what: "changed", target: null }),
      change(2),
      change(1, { what: "added", target: "To do" }),
    ],
  });
  open();
  const log = await screen.findByRole("log", { name: "Chat" });
  const lines = Array.from(log.querySelectorAll("p")).map((line) => {
    const time = line.querySelector("time")?.textContent ?? "";
    return line.textContent.replace(time, "").trim();
  });
  expect(lines).toEqual([
    "Codex added Dig to To do",
    "Codex moved Dig to Done",
    "Codex changed Dig",
    "Codex moved Dig to the trash",
    "Codex renamed the column Doing to Busy",
  ]);
});

/** What an agent did to a note. No task has anything to do with it. */
const noteChange = (id: number, more: Partial<AgentChange>) =>
  change(id, {
    what: "noteChanged",
    task: null,
    subject: "Ideas/Beds.md",
    target: null,
    ...more,
  });

test("what agents did to notes stands in the chat, with a way back where a text is kept", async () => {
  rooms({
    changes: [
      noteChange(4, { what: "noteTrashed", canRestore: true }),
      noteChange(3, { what: "noteMoved", target: "Beds.md" }),
      noteChange(2, { canRestore: true }),
      noteChange(1, { what: "noteAdded" }),
    ],
  });
  open();
  const log = await screen.findByRole("log", { name: "Chat" });
  const lines = Array.from(log.querySelectorAll("p")).map((line) => {
    const time = line.querySelector("time")?.textContent ?? "";
    return line.textContent.replace(time, "").replace(/\s+/g, " ").trim();
  });
  expect(lines).toEqual([
    "Codex added the note Ideas/Beds.md",
    "Codex changed the note Ideas/Beds.md Restore",
    "Codex moved the note Ideas/Beds.md to Beds.md",
    "Codex moved the note Ideas/Beds.md to the trash Restore",
  ]);
  expect(await axeViolations()).toEqual([]);
});

test("a note is restored only after the user confirmed it", async () => {
  vi.mocked(restoreNote).mockResolvedValue("Ideas/Beds.md");
  rooms({ changes: [noteChange(7, { canRestore: true })] });
  open();
  const button = await screen.findByRole("button", {
    name: "Restore Ideas/Beds.md",
  });
  fireEvent.click(button);
  const first = await screen.findByRole("dialog", {
    name: "Restore “Beds.md”?",
  });
  expect(first.textContent).toContain("later changes to it are undone too");
  expect(await axeViolations()).toEqual([]);
  fireEvent.click(within(first).getByRole("button", { name: "Cancel" }));
  await waitFor(() => {
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  expect(restoreNote).not.toHaveBeenCalled();

  fireEvent.click(button);
  fireEvent.click(await screen.findByRole("button", { name: "Restore note" }));
  expect(await screen.findByText("Note restored")).toBeDefined();
  expect(restoreNote).toHaveBeenCalledExactlyOnceWith("p1", 7);
  await waitFor(() => {
    expect(screen.queryByRole("dialog", { name: /^Restore/ })).toBeNull();
  });
});

test("a note that could not be restored says why, and the dialog stays", async () => {
  vi.mocked(restoreNote).mockRejectedValue(
    new CommandFailure("restore_note", { kind: "unsaved" }),
  );
  rooms({
    changes: [noteChange(7, { what: "noteTrashed", canRestore: true })],
  });
  open();
  const button = await screen.findByRole("button", { name: /^Restore/ });
  fireEvent.click(button);
  const dialog = await screen.findByRole("dialog");
  expect(dialog.textContent).toContain("comes back to its place");
  const confirm = within(dialog).getByRole("button", { name: "Restore note" });
  fireEvent.click(confirm);
  expect((await within(dialog).findByRole("alert")).textContent).toBe(
    "The note was not restored. This note has changes that are not saved yet.",
  );
  expect(screen.queryByText("Note restored")).toBeNull();
  await waitFor(() => {
    expect((confirm as HTMLButtonElement).disabled).toBe(false);
  });
});

test("a task's thread takes the chat's place and leads back to it", async () => {
  const sow = thread({
    task: { id: "t2", title: "Sow" },
    column: null,
    posts: 0,
    agents: [],
  });
  rooms(
    { posts: [post(1), post(2)], threads: [thread(), sow] },
    { posts: [post(7, { task: DIG })], changes: [change(1)] },
  );
  const { memory } = open();
  const chat = within(await screen.findByRole("log", { name: "Chat" }));
  expect(chat.queryByText("Post 7")).toBeNull();
  const cards = chat.getAllByRole("button");
  expect(cards[0].textContent).toMatch(/^Dig Doing CX 2 posts, last active/);
  expect(cards[1].textContent).toMatch(/^Sow Deleted\s+No posts yet/);
  expect(chat.getByRole("img", { name: "Codex" })).toBeDefined();
  expect(await axeViolations()).toEqual([]);

  fireEvent.change(await field(), { target: { value: "For all" } });
  fireEvent.click(cards[0]);
  const dig = within(await screen.findByRole("region", { name: "Dig" }));
  const back = dig.getByRole("button", { name: "Back to chat" });
  expect(document.activeElement).toBe(back);
  expect(await dig.findByText("Post 7")).toBeDefined();
  expect(dig.getByRole("log").textContent).toContain(
    "Codex moved this task to Done",
  );
  expect(screen.queryByRole("log", { name: "Chat" })).toBeNull();
  const list = within(screen.getByRole("region", { name: "Threads" }));
  const rows = list.getAllByRole("button");
  expect(rows.map((row) => row.textContent)).toEqual([
    "Dig Doing",
    "Sow Deleted",
  ]);
  expect(rows[0].getAttribute("aria-current")).toBe("true");
  expect(rows[1].getAttribute("aria-current")).toBeNull();
  expect(await axeViolations()).toEqual([]);

  // Its field writes about the task and knows nothing of what was typed in the chat.
  const text = dig.getByRole<HTMLTextAreaElement>("textbox", {
    name: "Write in this thread",
  });
  expect(text.value).toBe("");
  fireEvent.change(text, { target: { value: "Deeper" } });
  fireEvent.keyDown(text, { key: "Enter" });
  await waitFor(() => {
    expect(chatWrite).toHaveBeenCalledWith("p1", "Deeper", "t1");
  });

  fireEvent.click(back);
  expect((await field()).value).toBe("For all");
  fireEvent.change(await field(), { target: { value: "" } });
  expect(document.activeElement?.textContent).toMatch(/^Dig Doing/);

  fireEvent.click(list.getByRole("button", { name: /^Dig/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Open task" }));
  expect(memory.history).toEqual(["/agents", "/tasks"]);
  expect(takeTaskRequest()).toBe("t1");
});

test("the list of threads changes from one thread to another", async () => {
  const sow = thread({ task: { id: "t2", title: "Sow" }, inTrash: true });
  rooms({ threads: [thread(), sow] }, { posts: [post(1)] });
  open();
  const list = within(await screen.findByRole("region", { name: "Threads" }));
  fireEvent.click(await list.findByRole("button", { name: /^Dig/ }));
  const dig = within(await screen.findByRole("region", { name: "Dig" }));
  expect(await dig.findByText("Post 1")).toBeDefined();
  fireEvent.change(dig.getByRole("textbox"), { target: { value: "Deeper" } });
  // Nothing of one thread stands under another's title, not even while it loads.
  vi.mocked(chatRoom).mockImplementation(never);
  fireEvent.click(list.getByRole("button", { name: /^Sow/ }));
  const region = within(await screen.findByRole("region", { name: "Sow" }));
  expect(chatRoom).toHaveBeenLastCalledWith("p1", "t2", null);
  // One in the trash cannot be opened on the board, but still be written about.
  expect(region.getByText("In the trash")).toBeDefined();
  expect(region.queryByRole("button", { name: "Open task" })).toBeNull();
  expect(region.queryByText("Post 1")).toBeNull();
  expect(region.getByRole<HTMLTextAreaElement>("textbox").value).toBe("");

  fireEvent.click(list.getByRole("button", { name: /^Dig/ }));
  await screen.findByRole("region", { name: "Dig" });
  const text = screen.getByRole<HTMLTextAreaElement>("textbox");
  expect(text.value).toBe("Deeper");
  fireEvent.change(text, { target: { value: "" } });
});

test("switched off, a thread can be read but not written in", async () => {
  rooms({ threads: [thread()] }, { posts: [post(1)] });
  vi.mocked(meetingView).mockResolvedValue({ ...READY, allowed: false });
  open();
  const list = within(await screen.findByRole("region", { name: "Threads" }));
  fireEvent.click(await list.findByRole("button", { name: /^Dig/ }));
  expect(await screen.findByText("Post 1")).toBeDefined();
  expect(screen.queryByRole("textbox")).toBeNull();
});

test("the thread of a deleted task can only be read", async () => {
  rooms({ threads: [thread({ column: null })] }, { posts: [post(1)] });
  open();
  fireEvent.click(
    await within(
      await screen.findByRole("region", { name: "Threads" }),
    ).findByRole("button", { name: /^Dig/ }),
  );
  const region = within(await screen.findByRole("region", { name: "Dig" }));
  expect(await region.findByText("Post 1")).toBeDefined();
  expect(region.queryByRole("textbox")).toBeNull();
  expect(region.queryByRole("button", { name: "Open task" })).toBeNull();
});

test("a thread says how much others wrote in the chat meanwhile", async () => {
  rooms({ posts: [post(1)], threads: [thread()] });
  open();
  const chat = await screen.findByRole("log", { name: "Chat" });
  fireEvent.click(within(chat).getByRole("button", { name: /^Dig/ }));
  await screen.findByRole("button", { name: "Back to chat" });

  rooms({
    posts: [post(1), post(2), post(3, { author: "you" }), post(4)],
    threads: [thread()],
  });
  await changed({}, 2);
  fireEvent.click(
    await screen.findByRole("button", { name: "Back to chat 2 new" }),
  );
  expect(await screen.findByText("Post 4")).toBeDefined();
  // Once seen, they are not new any more.
  fireEvent.click(
    within(screen.getByRole("log", { name: "Chat" })).getByRole("button", {
      name: /^Dig/,
    }),
  );
  expect(
    await screen.findByRole("button", { name: "Back to chat" }),
  ).toBeDefined();
});

test("back in the chat the reader is where they left it", async () => {
  const height = vi
    .spyOn(Element.prototype, "scrollHeight", "get")
    .mockReturnValue(1000);
  vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(300);
  rooms({ posts: [post(1), post(2)], threads: [thread()] });
  open();
  const chat = () => screen.findByRole("log", { name: "Chat" });
  const visit = async () => {
    fireEvent.click(within(await chat()).getByRole("button", { name: /^Dig/ }));
    const name = /^Back to chat/;
    return screen.findByRole("button", { name });
  };
  const log = await chat();
  log.scrollTop = 120;
  fireEvent.scroll(log);
  fireEvent.click(await visit());
  expect((await chat()).scrollTop).toBe(120);
  expect(screen.queryByRole("button", { name: "New posts" })).toBeNull();

  // What came meanwhile moves nobody, but is told.
  const back = await visit();
  height.mockReturnValue(1400);
  const posts = [post(1), post(2), post(3, { atMs: Date.now() + 1000 })];
  rooms({ posts, threads: [thread()] });
  await changed({}, 2);
  fireEvent.click(back);
  expect((await chat()).scrollTop).toBe(120);
  fireEvent.click(screen.getByRole("button", { name: "New posts" }));
  expect((await chat()).scrollTop).toBe(1400);

  // Who was at the end is at the end again.
  fireEvent.scroll(await chat());
  const again = await visit();
  height.mockReturnValue(1800);
  fireEvent.click(again);
  expect((await chat()).scrollTop).toBe(1800);
});

test("Enter sends to everyone, Shift + Enter does not", async () => {
  open();
  const text = await field();
  const send = screen.getByRole<HTMLButtonElement>("button", { name: "Send" });
  expect(send.disabled).toBe(true);
  fireEvent.keyDown(text, { key: "Enter" });
  expect(chatWrite).not.toHaveBeenCalled();

  fireEvent.change(text, { target: { value: "Please wait" } });
  fireEvent.keyDown(text, { key: "Enter", shiftKey: true });
  fireEvent.keyDown(text, { key: "Enter", isComposing: true });
  expect(chatWrite).not.toHaveBeenCalled();

  vi.mocked(chatRoom).mockResolvedValue({
    ...EMPTY,
    posts: [post(1, { author: "you", writer: "", text: "Please wait" })],
  });
  fireEvent.keyDown(text, { key: "Enter" });
  fireEvent.keyDown(text, { key: "Enter" });
  await waitFor(() => {
    expect(text.value).toBe("");
  });
  expect(vi.mocked(chatWrite).mock.calls).toEqual([
    ["p1", "Please wait", null],
  ]);
  const log = within(await screen.findByRole("log"));
  expect(log.getByText("Please wait")).toBeDefined();
});

test("what could not be sent stays in the field, also after leaving the page", async () => {
  vi.mocked(chatWrite).mockRejectedValue(
    new CommandFailure("chat_write", { kind: "readOnly" }),
  );
  const { view } = open();
  fireEvent.change(await field(), { target: { value: "Still here" } });
  fireEvent.click(screen.getByRole("button", { name: "Send" }));
  expect((await screen.findByRole("alert")).textContent).toMatch(/^Not sent\./);
  expect((await field()).value).toBe("Still here");
  expect(await axeViolations()).toEqual([]);

  view.unmount();
  open();
  expect((await field()).value).toBe("Still here");
  fireEvent.change(await field(), { target: { value: "" } });
});

test("new posts come by themselves and earlier ones on request", async () => {
  vi.mocked(chatRoom).mockResolvedValue({
    ...EMPTY,
    posts: [post(5), post(6)],
    earlier: true,
  });
  open();
  await screen.findByText("Post 6");

  vi.mocked(chatRoom).mockResolvedValue({
    ...EMPTY,
    posts: [post(6), post(7)],
    earlier: true,
  });
  await changed({}, 2);
  expect(await screen.findByText("Post 7")).toBeDefined();

  vi.mocked(chatRoom).mockResolvedValue({
    ...EMPTY,
    posts: [post(3), post(4)],
  });
  fireEvent.click(screen.getByRole("button", { name: "Show earlier posts" }));
  await screen.findByText("Post 3");
  expect(chatRoom).toHaveBeenLastCalledWith("p1", null, 5);
  expect(texts()).toEqual(["Post 3", "Post 4", "Post 5", "Post 6", "Post 7"]);
  expect(
    screen.queryByRole("button", { name: "Show earlier posts" }),
  ).toBeNull();
});

test("a reader who scrolled up is told of new posts and not moved", async () => {
  vi.mocked(chatRoom).mockResolvedValue({ ...EMPTY, posts: [post(1)] });
  open();
  const log = await screen.findByRole("log");
  let height = 1000;
  Object.defineProperties(log, {
    scrollHeight: { get: () => height },
    clientHeight: { value: 300 },
  });
  const arrive = async (id: number, more: Partial<Post> = {}) => {
    height += 100;
    vi.mocked(chatRoom).mockResolvedValue({
      ...EMPTY,
      posts: [...Array(id).keys()].map((before) =>
        post(before + 1, before + 1 === id ? more : {}),
      ),
    });
    await changed({}, id);
    await screen.findByText(`Post ${String(id)}`);
  };

  // At the end: followed.
  log.scrollTop = 690;
  fireEvent.scroll(log);
  await arrive(2);
  expect(log.scrollTop).toBe(1100);
  expect(screen.queryByRole("button", { name: "New posts" })).toBeNull();

  // Further up: left alone, with a way down.
  log.scrollTop = 100;
  fireEvent.scroll(log);
  await arrive(3);
  expect(log.scrollTop).toBe(100);
  fireEvent.click(screen.getByRole("button", { name: "New posts" }));
  expect(log.scrollTop).toBe(1200);
  expect(screen.queryByRole("button", { name: "New posts" })).toBeNull();

  // One's own post always shows.
  log.scrollTop = 100;
  fireEvent.scroll(log);
  await arrive(4, { author: "you", writer: "" });
  expect(log.scrollTop).toBe(1300);
});

test("earlier posts do not push away what is being read", async () => {
  vi.mocked(chatRoom).mockResolvedValue({
    ...EMPTY,
    posts: [post(5)],
    earlier: true,
  });
  open();
  const log = await screen.findByRole("log");
  let height = 1000;
  Object.defineProperties(log, {
    scrollHeight: { get: () => height },
    clientHeight: { value: 300 },
  });
  log.scrollTop = 40;
  fireEvent.scroll(log);
  vi.mocked(chatRoom).mockImplementation(() => {
    height = 1800;
    return Promise.resolve({ ...EMPTY, posts: [post(4)] });
  });
  fireEvent.click(screen.getByRole("button", { name: "Show earlier posts" }));
  await screen.findByText("Post 4");
  expect(log.scrollTop).toBe(840);
});

test("posts that cannot be loaded say so, and trying again loads them", async () => {
  vi.mocked(chatRoom).mockRejectedValueOnce(
    new CommandFailure("chat_room", { kind: "locked" }),
  );
  open();
  expect(
    await screen.findByText("The posts could not be loaded"),
  ).toBeDefined();
  vi.mocked(chatRoom).mockResolvedValue({ ...EMPTY, posts: [post(1)] });
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByText("Post 1")).toBeDefined();

  // Later on, what is there stays.
  vi.mocked(chatRoom).mockRejectedValue(new Error("gone"));
  await changed({}, 2);
  expect((await screen.findByRole("alert")).textContent).toContain(
    "The newest posts could not be loaded.",
  );
  expect(screen.getByText("Post 1")).toBeDefined();
});

test("another project shows its own conversation, not the last one's", async () => {
  vi.mocked(chatRoom).mockImplementation((project) =>
    project === "p1"
      ? Promise.resolve({ ...EMPTY, posts: [post(1, { text: "In Garden" })] })
      : never(),
  );
  open();
  await screen.findByText("In Garden");
  fireEvent.change(await field(), { target: { value: "For Garden" } });
  await changed({ project: "p2", name: "Shed" }, 2);
  await waitFor(() => {
    expect(screen.queryByText("In Garden")).toBeNull();
  });
  expect((await field()).value).toBe("");
  await changed({}, 3);
  await screen.findByText("In Garden");
  expect((await field()).value).toBe("For Garden");
  fireEvent.change(await field(), { target: { value: "" } });
});

test("after an @ the agents here are suggested, and one is taken with Enter", async () => {
  vi.mocked(meetingView).mockResolvedValue({
    ...READY,
    agents: [
      { ...CODEX, id: 1, name: "Claude Code" },
      { ...CODEX, id: 2, name: "Codex" },
      { ...CODEX, id: 3, name: "Codex 2" },
    ],
  });
  open();
  const text = await field();
  fireEvent.change(text, { target: { value: "Please @co" } });
  const list = await screen.findByRole("listbox", {
    name: "Agents to mention",
  });
  const names = () =>
    within(list)
      .getAllByRole("option")
      .map((one) => [one.textContent, one.getAttribute("aria-selected")]);
  expect(names()).toEqual([
    ["Codex", "true"],
    ["Codex 2", "false"],
  ]);
  expect(text.getAttribute("aria-activedescendant")).toBe(
    within(list).getByRole("option", { name: "Codex" }).id,
  );
  fireEvent.keyDown(text, { key: "ArrowDown" });
  expect(names()[1]).toEqual(["Codex 2", "true"]);
  fireEvent.keyDown(text, { key: "ArrowDown" });
  expect(names()[0]).toEqual(["Codex", "true"]);
  fireEvent.keyDown(text, { key: "ArrowUp" });

  // Enter takes the name instead of sending.
  fireEvent.keyDown(text, { key: "Enter" });
  expect(text.value).toBe("Please @Codex 2 ");
  expect(chatWrite).not.toHaveBeenCalled();
  expect(screen.queryByRole("listbox")).toBeNull();
  expect(await axeViolations()).toEqual([]);

  fireEvent.keyDown(text, { key: "Enter" });
  await waitFor(() => {
    expect(chatWrite).toHaveBeenCalledWith("p1", "Please @Codex 2 ", null);
  });
});

test("Escape closes the suggestions, a click takes one, and other text gets none", async () => {
  vi.mocked(meetingView).mockResolvedValue({
    ...READY,
    agents: [{ ...CODEX, name: "Claude Code" }],
  });
  open();
  const text = await field();
  fireEvent.change(text, { target: { value: "mail@cl" } });
  expect(screen.queryByRole("listbox")).toBeNull();

  fireEvent.change(text, { target: { value: "@cl" } });
  await screen.findByRole("listbox");
  fireEvent.keyDown(text, { key: "Escape" });
  expect(screen.queryByRole("listbox")).toBeNull();
  fireEvent.change(text, { target: { value: "@cla" } });
  expect(screen.queryByRole("listbox")).toBeNull();

  fireEvent.change(text, { target: { value: "@cla and @" } });
  fireEvent.click(await screen.findByRole("option", { name: "Claude Code" }));
  expect(text.value).toBe("@cla and @Claude Code ");
});

test("mentions wake agents only when switched on, and the page says so", async () => {
  vi.mocked(allowWaking).mockResolvedValue();
  vi.mocked(meetingView).mockResolvedValue({
    ...READY,
    agents: [{ ...CODEX, name: "Claude Code", wakeable: true }],
  });
  open();
  const control = await screen.findByRole("switch", {
    name: "Mentions wake agents",
  });
  expect(control.getAttribute("aria-checked")).toBe("false");
  expect(screen.queryByText("Wakes when mentioned")).toBeNull();

  fireEvent.click(control);
  await waitFor(() => {
    expect(allowWaking).toHaveBeenCalledWith("p1", true);
  });
  const until = new Date(2027, 0, 5, 14, 30).getTime();
  await changed(
    {
      waking: true,
      wakePausedUntilMs: until,
      agents: [{ ...CODEX, name: "Claude Code", wakeable: true }],
    },
    2,
  );
  expect(await screen.findByText("Wakes when mentioned")).toBeDefined();
  expect(
    (await screen.findByRole("status", { name: "" })).textContent,
  ).toContain("only your mentions wake them");
  expect(await axeViolations()).toEqual([]);
});

test("the text for each program can be copied, and a failure says what to do", async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>();
  writeText.mockResolvedValue();
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  open();

  fireEvent.click(
    await screen.findByRole("button", { name: "Connect an agent" }),
  );
  fireEvent.click(
    await screen.findByRole("button", {
      name: "Copy for Claude Code in VS Code",
    }),
  );
  expect(writeText).toHaveBeenCalledWith(
    '"C:\\Apps\\liurium.exe" --agent-helper',
  );
  expect(await screen.findByText("Copied.")).toBeDefined();

  writeText.mockRejectedValue(new Error("denied"));
  fireEvent.click(screen.getByRole("button", { name: "Copy for Codex" }));
  expect(await screen.findByText(/Could not copy/)).toBeDefined();
});

test("without a connection for agents the page says so instead of how to connect", async () => {
  vi.mocked(meetingView).mockResolvedValue({ ...READY, helper: null });
  open();
  expect((await screen.findByRole("alert")).textContent).toContain(
    "Restart Liurium",
  );
  expect(screen.queryByRole("button", { name: "Connect an agent" })).toBeNull();
});

test("without a project the page leads to Projects and waits for nothing", async () => {
  vi.mocked(meetingView).mockResolvedValue({ state: "noProject" });
  const { memory } = open();
  fireEvent.click(
    await screen.findByRole("button", { name: "Go to Projects" }),
  );
  expect(memory.history).toEqual(["/agents", "/projects"]);
  expect(waitMeeting).not.toHaveBeenCalled();
  expect(chatRoom).not.toHaveBeenCalled();
});

test("a failure is shown, and trying again loads the page", async () => {
  vi.mocked(meetingView).mockRejectedValueOnce(
    new CommandFailure("meeting_view", { kind: "locked" }),
  );
  open();
  expect(await screen.findByText("Agents could not be shown")).toBeDefined();
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await theSwitch()).toBeDefined();
});

test("a failed wait is tried again later, and none is left after leaving", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  vi.mocked(waitMeeting)
    .mockReset()
    .mockRejectedValueOnce(new Error("gone"))
    .mockImplementation(never);
  const { view } = open();
  await theSwitch();
  await waitFor(() => {
    expect(waitMeeting).toHaveBeenCalledTimes(1);
  });
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(waitMeeting).toHaveBeenCalledTimes(2);

  vi.mocked(waitMeeting).mockRejectedValue(new Error("gone"));
  view.unmount();
  const calls = vi.mocked(meetingView).mock.calls.length;
  await vi.advanceTimersByTimeAsync(20000);
  expect(meetingView).toHaveBeenCalledTimes(calls);
});

test("the panel's width can be changed and stays in a thread", async () => {
  rooms({ posts: [post(1)], threads: [thread()] });
  open();
  const divider = await screen.findByRole("separator", { name: "Panel width" });
  fireEvent.keyDown(divider, { key: "ArrowLeft" });
  fireEvent.click(
    within(screen.getByRole("log")).getByRole("button", { name: /^Dig/ }),
  );
  await screen.findByRole("region", { name: "Dig" });
  expect(
    document
      .querySelector<HTMLElement>('[data-columns="agents-panel"]')
      ?.style.getPropertyValue("--width-agents-panel"),
  ).toBe("336px");
  expect(await axeViolations()).toEqual([]);
  window.localStorage.clear();
});
