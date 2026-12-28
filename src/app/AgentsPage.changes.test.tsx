import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { Router } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import {
  agentAvailability,
  answerSession,
  chatRoom,
  getCurrentProject,
  lowerSession,
  type MeetingView,
  meetingView,
  restoreSessionFile,
  type SessionChangedFile,
  type SessionEntry,
  type SessionInfo,
  type SessionQuestion,
  sessionList,
  sessionView,
  startSession,
  waitMeeting,
  waitSessions,
} from "../lib/ipc/commands";
import { CommandFailure } from "../lib/ipc/errors";
import { axeViolations } from "../test/axe";
import { NotificationProvider } from "../ui/Notifications";
import { AgentsPage } from "./AgentsPage";
import { READY_AFTER_MS } from "./agents/Question";
import { clearSessionRequest, requestSession } from "./agents/sessionRequest";

// Sessions that change files, with the user's approval and Restore (M5-019).

vi.mock("../lib/ipc/commands", () => ({
  agentAvailability: vi.fn(),
  allowAgents: vi.fn(),
  answerSession: vi.fn(),
  chatRoom: vi.fn(),
  chatWrite: vi.fn(),
  getCurrentProject: vi.fn(),
  lowerSession: vi.fn(),
  meetingView: vi.fn(),
  restoreNote: vi.fn(),
  restoreSessionFile: vi.fn(),
  sayToSession: vi.fn(),
  sessionList: vi.fn(),
  sessionView: vi.fn(),
  startSession: vi.fn(),
  stopSession: vi.fn(),
  waitMeeting: vi.fn(),
  waitSessions: vi.fn(),
}));

const READY: Extract<MeetingView, { state: "ready" }> = {
  state: "ready",
  project: "p1",
  name: "Garden",
  allowed: false,
  waking: false,
  wakePausedUntilMs: null,
  helper: "x",
  agents: [],
  revision: 1,
};

interface Held {
  info: SessionInfo;
  entries: SessionEntry[];
  questions: SessionQuestion[];
  changed: SessionChangedFile[];
}
let held: Held[];
let wake: () => void;
let revision: number;

function session(id: number, more: Partial<SessionInfo> = {}): Held {
  const one: Held = {
    info: {
      id,
      title: `Session ${String(id)}`,
      phase: "yourTurn",
      level: "editWithApproval",
      sinceMs: Date.now() - 4 * 60000,
      endedMs: null,
      ...more,
    },
    entries: [],
    questions: [],
    changed: [],
  };
  held.unshift(one);
  return one;
}

const QUESTION: SessionQuestion = {
  id: 5,
  target: "src/auth/refresh.rs",
  created: false,
  sensitive: false,
  restorable: true,
  hunks: [
    {
      oldStart: 44,
      newStart: 44,
      lines: [
        { kind: "same", text: "fn refresh() {" },
        { kind: "removed", text: "  let old = read();" },
        { kind: "added", text: "  let _held = lock();" },
        { kind: "same", text: "}" },
      ],
    },
  ],
};

/** A session that asks to change a file, and waits. */
function asking(question: SessionQuestion = QUESTION): Held {
  const one = session(1, { phase: "waiting" });
  one.entries.push(
    { what: "you", text: "Put a lock around refresh()." },
    { what: "asked", question: question.id, target: question.target },
  );
  one.questions.push(question);
  return one;
}

/** Rust wakes the waiting page. */
function changed() {
  revision += 1;
  act(() => {
    wake();
  });
}

beforeEach(() => {
  vi.resetAllMocks();
  clearSessionRequest();
  held = [];
  revision = 1;
  wake = () => undefined;
  vi.mocked(meetingView).mockResolvedValue(READY);
  vi.mocked(waitMeeting).mockReturnValue(new Promise(() => undefined));
  vi.mocked(chatRoom).mockResolvedValue({
    posts: [],
    earlier: false,
    changes: [],
    threads: [],
  });
  vi.mocked(getCurrentProject).mockResolvedValue({
    state: "open",
    project: {
      id: "p1",
      name: "Garden",
      folder: String.raw`D:\Code\garden`,
      readOnly: false,
      syncedBy: null,
    },
  });
  vi.mocked(agentAvailability).mockResolvedValue([
    { provider: "claudeCode", availability: "ready" },
  ]);
  vi.mocked(sessionList).mockImplementation(() =>
    Promise.resolve({ sessions: held.map(({ info }) => info), revision }),
  );
  vi.mocked(waitSessions).mockImplementation(
    () =>
      new Promise((resolve) => {
        wake = () => {
          resolve(revision);
        };
      }),
  );
  vi.mocked(sessionView).mockImplementation((id, seen) => {
    const one = held.find(({ info }) => info.id === id);
    return one === undefined
      ? Promise.reject(new CommandFailure("session_view", { kind: "notFound" }))
      : Promise.resolve({
          info: one.info,
          entries: one.entries.slice(seen),
          seen: one.entries.length,
          questions: one.questions,
          changed: one.changed,
          dropped: 0,
        });
  });
});

function show() {
  return render(
    <NotificationProvider>
      <Router hook={memoryLocation({ path: "/agents" }).hook}>
        <main>
          <AgentsPage />
        </main>
      </Router>
    </NotificationProvider>,
  );
}

const button = (name: string | RegExp) =>
  screen.getByRole<HTMLButtonElement>("button", { name });

async function openSession() {
  fireEvent.click(await screen.findByRole("button", { name: /Session 1/ }));
  return screen.findByRole("log", { name: "Session" });
}

async function question(name: RegExp = /refresh\.rs/) {
  return screen.findByRole("region", { name });
}

const pause = (ms: number) =>
  act(
    () =>
      new Promise<void>((resolve) => {
        window.setTimeout(resolve, ms);
      }),
  );

test("a question has the focus on No, and an early Allow does nothing (T19)", async () => {
  asking();
  vi.mocked(answerSession).mockResolvedValue(undefined);
  show();
  await openSession();
  const card = await question();
  const no = within(card).getByRole("button", { name: "No" });
  await waitFor(() => {
    expect(document.activeElement).toBe(no);
  });
  expect(within(card).getByText("Enter alone says no.")).toBeDefined();

  fireEvent.click(within(card).getByRole("button", { name: "Allow" }));
  fireEvent.click(
    within(card).getByRole("button", {
      name: "Allow this file for this session",
    }),
  );
  expect(answerSession).not.toHaveBeenCalled();

  // "No" counts at once.
  fireEvent.click(no);
  await waitFor(() => {
    expect(answerSession).toHaveBeenCalledWith(1, 5, "no");
  });
  expect(answerSession).toHaveBeenCalledTimes(1);
});

test("after the short wait Allow counts, and the answer stands in the text", async () => {
  const one = asking();
  vi.mocked(answerSession).mockResolvedValue(undefined);
  show();
  await openSession();
  const card = await question();
  await pause(READY_AFTER_MS + 50);

  fireEvent.click(
    within(card).getByRole("button", {
      name: "Allow this file for this session",
    }),
  );
  await waitFor(() => {
    expect(answerSession).toHaveBeenCalledWith(1, 5, "yesForFile");
  });

  one.questions = [];
  one.info = { ...one.info, phase: "running" };
  one.entries.push(
    { what: "answered", question: 5, answer: "yesForFile" },
    { what: "wrote", target: "src/auth/refresh.rs", written: "changed" },
  );
  changed();

  const log = screen.getByRole("log", { name: "Session" });
  await within(log).findByText(/You allowed changes for this session to/);
  expect(screen.queryByRole("region", { name: /refresh\.rs/ })).toBeNull();
  expect(within(log).getByText("Changed").closest("p")?.textContent).toBe(
    "Changed src/auth/refresh.rs",
  );
});

test("old and new stand side by side, with each side's line numbers", async () => {
  asking();
  show();
  await openSession();
  const card = await question();
  const row = within(card)
    .getByText("let old = read();", { exact: false })
    .closest("tr");
  expect(row?.textContent).toBe(
    "45Removed:   let old = read();45Added:   let _held = lock();",
  );
  expect(
    within(card).getByText("1 place: 1 line added, 1 removed"),
  ).toBeDefined();
  expect(within(card).getByText(/You can restore it/)).toBeDefined();
  expect(await axeViolations()).toEqual([]);
});

test("characters that hide or turn text are named in the question", async () => {
  asking({
    ...QUESTION,
    target: "src/a\u202Eb.rs",
    hunks: [
      {
        oldStart: 1,
        newStart: 1,
        lines: [{ kind: "added", text: "let admin\u200B = true;" }],
      },
    ],
  });
  show();
  await openSession();
  const card = await question(/U\+202E/);
  expect(card.textContent).not.toContain("\u202E");
  expect(card.textContent).not.toContain("\u200B");
  expect(within(card).getByText("U+200B")).toBeDefined();
});

test("a file that runs programs by itself asks with a warning and never for the session", async () => {
  asking({ ...QUESTION, target: "package.json", sensitive: true });
  show();
  await openSession();
  const card = await question(/package\.json/);
  expect(
    within(card).getByText(/runs or configures programs by itself/),
  ).toBeDefined();
  expect(
    within(card).queryByRole("button", {
      name: "Allow this file for this session",
    }),
  ).toBeNull();
  expect(within(card).getByRole("button", { name: "Allow" })).toBeDefined();
});

test("a new file shows only its new side and says where Restore puts it", async () => {
  asking({
    ...QUESTION,
    target: "src/auth/refresh_test.rs",
    created: true,
    hunks: [
      {
        oldStart: 0,
        newStart: 1,
        lines: [
          { kind: "added", text: "#[test]" },
          { kind: "added", text: "fn two() {}" },
        ],
      },
    ],
  });
  show();
  await openSession();
  const card = await question(/refresh_test\.rs/);
  expect(within(card).getByRole("heading").textContent).toBe(
    "Create src/auth/refresh_test.rs?",
  );
  expect(within(card).getByText("new file, 2 lines")).toBeDefined();
  expect(
    within(card).getByText("fn two() {}").closest("tr")?.children,
  ).toHaveLength(2);
  expect(
    within(card).getByText(/puts the new file in the project’s trash/),
  ).toBeDefined();
});

test("a file without a copy says before the answer that it cannot be restored", async () => {
  asking({ ...QUESTION, restorable: false });
  show();
  await openSession();
  const card = await question();
  expect(
    within(card).getByText(/this change cannot be restored/),
  ).toBeDefined();
  expect(
    within(card).queryByRole("button", {
      name: "Allow this file for this session",
    }),
  ).toBeNull();
});

test("a session that waits is marked in the list, and the field says why", async () => {
  asking();
  show();
  const entry = await screen.findByRole("button", { name: /Session 1/ });
  expect(within(entry).getByText("Waiting for you").dataset.waiting).toBe("");
  fireEvent.click(entry);
  await screen.findByRole("textbox", {
    name: "Claude Code waits for your answer above",
  });
  expect(
    screen.getByText("Claude Code waits for your answer before it goes on."),
  ).toBeDefined();
});

test("an answer Rust refuses is said, and the question is read again", async () => {
  asking();
  vi.mocked(answerSession).mockRejectedValue(
    new CommandFailure("answer_session", { kind: "invalidAnswer" }),
  );
  show();
  await openSession();
  const card = await question();
  const views = vi.mocked(sessionView).mock.calls.length;
  fireEvent.click(within(card).getByRole("button", { name: "No" }));
  await within(card).findByText(/The answer was not taken/);
  expect(vi.mocked(sessionView).mock.calls.length).toBeGreaterThan(views);
});

test("refusals and changes that could not be made stand in the text", async () => {
  const one = session(1);
  one.entries.push(
    { what: "you", text: "Change it" },
    { what: "refused", target: ".env", reason: "level" },
    { what: "wrote", target: "notes/plan.md", written: "unsaved" },
    { what: "asked", question: 2, target: "src/b.rs" },
    { what: "unanswered", question: 2 },
  );
  show();
  const log = await openSession();
  expect((await within(log).findByText(".env")).closest("p")?.textContent).toBe(
    "Refused .env Not allowed at this session’s level.",
  );
  expect(
    within(log).getByText("notes/plan.md").closest("p")?.dataset.refused,
  ).toBe("");
  expect(within(log).getByText(/No answer in 15 minutes/).textContent).toBe(
    "No answer in 15 minutes, so Liurium said no to the change to src/b.rs.",
  );
});

test("a running session's level can only go down", async () => {
  session(1, { level: "editFreely" });
  vi.mocked(lowerSession).mockResolvedValue(undefined);
  show();
  await openSession();
  fireEvent.click(button(/Edit freely\. Lower what this session may do/));
  const items = await screen.findAllByRole("menuitem");
  expect(items.map(({ textContent }) => textContent)).toEqual([
    "Lower to Read only",
    "Lower to Edit with approval",
  ]);
  fireEvent.click(items[0]);
  await waitFor(() => {
    expect(lowerSession).toHaveBeenCalledWith(1, "readOnly");
  });
});

test("a session that reads only has no level to choose", async () => {
  session(1, { level: "readOnly" });
  show();
  await openSession();
  const region = screen.getByRole("region", { name: "Session 1" });
  expect(within(region).getByText("Read only")).toBeDefined();
  expect(screen.queryByRole("button", { name: /Lower what/ })).toBeNull();
});

test("the start dialog offers the levels, Read only first", async () => {
  vi.mocked(startSession).mockImplementation((_, prompt) => {
    session(1, { title: prompt, phase: "starting" });
    return Promise.resolve({ state: "started", id: 1 });
  });
  requestSession("Fix the race");
  show();
  const dialog = await screen.findByRole("dialog");
  const radios = within(dialog).getAllByRole("radio");
  expect(radios.map((radio) => radio.getAttribute("aria-checked"))).toEqual([
    "true",
    "false",
    "false",
  ]);
  fireEvent.click(
    within(dialog).getByRole("radio", { name: "Edit with approval" }),
  );
  await waitFor(() => {
    expect(button("Start session").disabled).toBe(false);
  });
  expect(await axeViolations()).toEqual([]);
  fireEvent.click(button("Start session"));
  await waitFor(() => {
    expect(startSession).toHaveBeenCalledWith(
      "p1",
      "Fix the race",
      "editWithApproval",
    );
  });
});

test("while another session may edit, a new one can only read (T21)", async () => {
  session(2, { level: "editWithApproval" });
  vi.mocked(startSession).mockResolvedValue({ state: "started", id: 3 });
  requestSession("Look");
  show();
  const dialog = await screen.findByRole("dialog");
  await within(dialog).findByText(/Only one session at a time may/);
  const edit = within(dialog).getByRole("radio", { name: "Edit freely" });
  expect(edit.getAttribute("aria-disabled")).toBe("true");
  fireEvent.click(edit);
  expect(
    within(dialog)
      .getByRole("radio", { name: "Read only" })
      .getAttribute("aria-checked"),
  ).toBe("true");
  await waitFor(() => {
    expect(button("Start session").disabled).toBe(false);
  });
  fireEvent.click(button("Start session"));
  await waitFor(() => {
    expect(startSession).toHaveBeenCalledWith("p1", "Look", "readOnly");
  });
});

test("changed files are listed with Restore, which asks first", async () => {
  const one = session(1);
  one.changed.push(
    { target: "src/a.rs", key: "src/a.rs", created: false, restorable: true },
    {
      target: "src/new.rs",
      key: "src/new.rs",
      created: true,
      restorable: true,
    },
    { target: "big.bin", key: "big.bin", created: false, restorable: false },
  );
  vi.mocked(restoreSessionFile).mockResolvedValue("src/a.rs");
  show();
  await openSession();
  const list = await screen.findByRole("region", {
    name: "Changed by this session",
  });
  expect(within(list).getByText("Created")).toBeDefined();
  expect(within(list).getByText("Changed, cannot be restored")).toBeDefined();
  expect(
    within(list).getAllByRole("button", { name: /^Restore/ }),
  ).toHaveLength(2);

  fireEvent.click(
    within(list).getByRole("button", { name: "Restore src/a.rs" }),
  );
  const dialog = await screen.findByRole("dialog", {
    name: "Restore this file?",
  });
  expect(restoreSessionFile).not.toHaveBeenCalled();
  fireEvent.click(within(dialog).getByRole("button", { name: "Restore file" }));

  await waitFor(() => {
    expect(restoreSessionFile).toHaveBeenCalledWith(1, "src/a.rs");
  });
  await screen.findByText("File restored");
});

test("a restore Rust refuses keeps the dialog and says why", async () => {
  session(1).changed.push({
    target: "src/a.rs",
    key: "src/a.rs",
    created: false,
    restorable: true,
  });
  vi.mocked(restoreSessionFile).mockRejectedValue(
    new CommandFailure("restore_session_file", { kind: "unsaved" }),
  );
  show();
  await openSession();
  fireEvent.click(
    await screen.findByRole("button", { name: "Restore src/a.rs" }),
  );
  const dialog = await screen.findByRole("dialog", {
    name: "Restore this file?",
  });
  fireEvent.click(within(dialog).getByRole("button", { name: "Restore file" }));
  await within(dialog).findByText(/The file was not restored/);
});
