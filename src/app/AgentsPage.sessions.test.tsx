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
  chatRoom,
  getCurrentProject,
  type MeetingView,
  meetingView,
  sayToSession,
  type SessionEntry,
  type SessionInfo,
  sessionList,
  sessionView,
  startSession,
  stopSession,
  waitMeeting,
  waitSessions,
} from "../lib/ipc/commands";
import { CommandFailure } from "../lib/ipc/errors";
import { axeViolations } from "../test/axe";
import { NotificationProvider } from "../ui/Notifications";
import { AgentsPage } from "./AgentsPage";
import {
  clearSessionRequest,
  requestSession,
  sessionRequest,
} from "./agents/sessionRequest";

// Sessions with Claude Code that the user starts in Liurium (M5-007).

vi.mock("../lib/ipc/commands", () => ({
  agentAvailability: vi.fn(),
  allowAgents: vi.fn(),
  chatRoom: vi.fn(),
  chatWrite: vi.fn(),
  getCurrentProject: vi.fn(),
  meetingView: vi.fn(),
  restoreNote: vi.fn(),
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
const FOLDER = String.raw`D:\Code\garden`;

/** The sessions as Rust would hold them. */
let held: { info: SessionInfo; entries: SessionEntry[] }[];
let wake: () => void;
let revision: number;

function session(id: number, more: Partial<SessionInfo> = {}) {
  const info: SessionInfo = {
    id,
    title: `Session ${String(id)}`,
    phase: "yourTurn",
    level: "readOnly",
    sinceMs: Date.now() - 6 * 60000,
    endedMs: null,
    ...more,
  };
  const one = { info, entries: [] as SessionEntry[] };
  held.unshift(one);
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
      folder: FOLDER,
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
          questions: [],
          changed: [],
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

async function openDialog() {
  fireEvent.click(await screen.findByRole("button", { name: "New session" }));
  return screen.findByRole("dialog", { name: "New Claude Code session" });
}

async function openSession(name: RegExp) {
  fireEvent.click(await screen.findByRole("button", { name }));
  return screen.findByRole("log", { name: "Session" });
}

test("showing the page looks up no program and starts nothing", async () => {
  session(1);
  show();
  await screen.findByRole("button", { name: /Session 1/ });
  expect(agentAvailability).not.toHaveBeenCalled();
  expect(startSession).not.toHaveBeenCalled();
});

test("the dialog says what counts before a start, and Start sends the text", async () => {
  vi.mocked(startSession).mockImplementation((_, prompt) => {
    session(7, { title: prompt, phase: "starting" });
    return Promise.resolve({ state: "started", id: 7 });
  });
  show();
  const dialog = await openDialog();
  for (const words of [FOLDER, /your own Claude account/, /\.env/]) {
    expect(within(dialog).getByText(words)).toBeDefined();
  }
  // Every session starts as Read only (M5-019).
  expect(
    within(dialog)
      .getByRole("radio", { name: "Read only" })
      .getAttribute("aria-checked"),
  ).toBe("true");
  expect(button("Start session").disabled).toBe(true);
  fireEvent.change(within(dialog).getByRole("textbox"), {
    target: { value: "Why does it fail?" },
  });
  await waitFor(() => {
    expect(button("Start session").disabled).toBe(false);
  });
  expect(await axeViolations()).toEqual([]);
  expect(startSession).not.toHaveBeenCalled();

  fireEvent.click(button("Start session"));

  await screen.findByRole("log", { name: "Session" });
  expect(startSession).toHaveBeenCalledWith(
    "p1",
    "Why does it fail?",
    "readOnly",
  );
  expect(startSession).toHaveBeenCalledTimes(1);
  expect(
    screen.getByRole("heading", { name: "Why does it fail?" }),
  ).toBeDefined();
});

test("what is missing is said, nothing can start, and it can be checked again", async () => {
  vi.mocked(agentAvailability).mockResolvedValueOnce([
    { provider: "claudeCode", availability: "notSignedIn" },
  ]);
  requestSession("Dig");
  show();
  await screen.findByText(/Claude Code is not signed in/);
  expect(button("Start session").disabled).toBe(true);

  fireEvent.click(button("Check again"));

  await waitFor(() => {
    expect(button("Start session").disabled).toBe(false);
  });
  expect(screen.queryByText(/not signed in/)).toBeNull();
});

test("a start that Rust refuses keeps the dialog and the text", async () => {
  vi.mocked(startSession)
    .mockRejectedValueOnce(
      new CommandFailure("start_session", { kind: "tooManySessions" }),
    )
    .mockResolvedValueOnce({ state: "unavailable", availability: "tooOld" });
  requestSession("Dig");
  show();
  await waitFor(() => {
    expect(button("Start session").disabled).toBe(false);
  });
  fireEvent.click(button("Start session"));
  await screen.findByText(/Three agent sessions are open already/);
  expect(screen.getByRole<HTMLTextAreaElement>("textbox").value).toBe("Dig");

  await waitFor(() => {
    expect(button("Start session").disabled).toBe(false);
  });
  fireEvent.click(button("Start session"));
  await screen.findByText(/too old for Liurium/);
  expect(screen.queryByRole("log", { name: "Session" })).toBeNull();
});

test("a text over the limit of one message cannot be started", async () => {
  // Two bytes each, so it counts bytes and not letters.
  requestSession("ä".repeat(33 * 1024));
  show();
  await screen.findByText(/This text is too long/);
  await waitFor(() => {
    expect(agentAvailability).toHaveBeenCalled();
  });
  expect(button("Start session").disabled).toBe(true);
});

test("a task's text waits in the dialog and is sent only by Start", async () => {
  requestSession("Dig\n\nDeep");
  show();
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByRole<HTMLTextAreaElement>("textbox").value).toBe(
    "Dig\n\nDeep",
  );
  expect(sessionRequest()).toBeNull();
  fireEvent.click(button("Cancel"));
  await waitFor(() => {
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  expect(startSession).not.toHaveBeenCalled();
});

test("folder, level, state, time and Stop are in sight in a session", async () => {
  session(1);
  show();
  await openSession(/Session 1/);
  const region = screen.getByRole("region", { name: "Session 1" });
  for (const words of ["Read only", FOLDER, "Your turn", "6 min"]) {
    expect(within(region).getByText(words)).toBeDefined();
  }
  expect(button("Stop").disabled).toBe(false);
  expect(await axeViolations()).toEqual([]);
});

test("what the agent writes is text and never markup or a link", async () => {
  const nasty =
    '<img src=x onerror="alert(1)"> [click](https://evil.example) **bold**';
  session(1).entries.push(
    { what: "you", text: "Look" },
    { what: "agent", text: nasty, cut: false },
  );
  show();
  const log = await openSession(/Session 1/);
  await within(log).findByText(nasty);
  expect(log.querySelector("img, a, strong, script")).toBeNull();
});

test("looks are folded, a refused one is always in sight", async () => {
  session(1).entries.push(
    { what: "you", text: "Look" },
    { what: "looked", look: "read", target: "src/a.rs", outcome: "done" },
    { what: "looked", look: "read", target: "gone.md", outcome: "failed" },
    { what: "looked", look: "read", target: ".env", outcome: "refused" },
  );
  show();
  const log = await openSession(/Session 1/);
  const fold = await within(log).findByRole("button", {
    name: "Looked at 2 places",
  });
  expect(within(log).getByText(".env").closest("li")?.textContent).toBe(
    "Refused .env",
  );
  expect(within(log).queryByText("src/a.rs")).toBeNull();

  fireEvent.click(fold);

  expect(fold.getAttribute("aria-expanded")).toBe("true");
  expect(within(log).getByText("src/a.rs")).toBeDefined();
  expect(within(log).getByText("gone.md").closest("li")?.textContent).toBe(
    "Could not read gone.md",
  );
});

test("the user answers only when it is their turn", async () => {
  const one = session(1, { phase: "running" });
  vi.mocked(sayToSession).mockResolvedValue(undefined);
  show();
  await openSession(/Session 1/);
  const field = await screen.findByRole("textbox", {
    name: "Write to Claude Code",
  });
  fireEvent.change(field, { target: { value: "And the timeout?" } });
  expect(button("Send").disabled).toBe(true);
  fireEvent.keyDown(field, { key: "Enter" });
  expect(sayToSession).not.toHaveBeenCalled();

  one.info = { ...one.info, phase: "yourTurn" };
  one.entries.push({ what: "agent", text: "Found it.", cut: false });
  changed();

  await screen.findByText("Found it.");
  await waitFor(() => {
    expect(button("Send").disabled).toBe(false);
  });
  fireEvent.keyDown(field, { key: "Enter" });
  await waitFor(() => {
    expect(sayToSession).toHaveBeenCalledWith(1, "And the timeout?");
  });
});

test("Stop ends only this session, and the end is said", async () => {
  session(2);
  const one = session(1);
  vi.mocked(stopSession).mockResolvedValue(undefined);
  show();
  await openSession(/Session 1/);
  const stop = button("Stop");
  stop.focus();
  fireEvent.click(stop);
  expect(stopSession).toHaveBeenCalledWith(1);
  expect(stop.disabled).toBe(true);

  one.info = { ...one.info, phase: "stopped", endedMs: Date.now() };
  changed();

  await screen.findByText("You stopped this session.");
  expect(screen.queryByRole("button", { name: "Stop" })).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull();
  expect(stopSession).toHaveBeenCalledTimes(1);
});

test("a session that could not be stopped says so and can be stopped again", async () => {
  session(1);
  vi.mocked(stopSession).mockRejectedValue(
    new CommandFailure("stop_session", { kind: "internal" }),
  );
  show();
  await openSession(/Session 1/);
  fireEvent.click(button("Stop"));
  await screen.findByText(/The session was not stopped/);
  expect(button("Stop").disabled).toBe(false);
});

test("every way a session can end has its own words", async () => {
  session(1, { phase: "notAsAsked", endedMs: Date.now() });
  session(2, { phase: "noStart", endedMs: Date.now() });
  show();
  await openSession(/Session 1/);
  await screen.findByText(/did not run the way Liurium started it/);
  fireEvent.click(button(/Session 2/));
  await screen.findByText(/did not start in time/);
});

test("sessions work while outside agents are switched off, and lead back", async () => {
  session(1);
  show();
  await openSession(/Session 1/);
  expect(button(/Session 1/).getAttribute("aria-current")).toBe("true");
  fireEvent.click(button("Back"));
  await screen.findByText(/does not need this switch/);
  expect(button(/Session 1/).getAttribute("aria-current")).toBeNull();
});

test("a session that cannot be read says why and can be tried again", async () => {
  session(1);
  vi.mocked(sessionView).mockRejectedValueOnce(
    new CommandFailure("session_view", { kind: "internal" }),
  );
  show();
  fireEvent.click(await screen.findByRole("button", { name: /Session 1/ }));
  await screen.findByText("The session could not be loaded");
  fireEvent.click(button("Try again"));
  await screen.findByRole("log", { name: "Session" });
});
