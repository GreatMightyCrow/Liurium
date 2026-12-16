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
  allowAgents,
  type MeetingAgent,
  type MeetingView,
  meetingView,
  waitMeeting,
} from "../lib/ipc/commands";
import { CommandFailure } from "../lib/ipc/errors";
import { axeViolations } from "../test/axe";
import { AgentsPage } from "./AgentsPage";

vi.mock("../lib/ipc/commands", () => ({
  allowAgents: vi.fn(),
  meetingView: vi.fn(),
  waitMeeting: vi.fn(),
}));

type Ready = Extract<MeetingView, { state: "ready" }>;

const READY: Ready = {
  state: "ready",
  project: "p1",
  name: "Garden",
  allowed: true,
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
};

const never = () => new Promise<never>(() => {});

beforeEach(() => {
  vi.mocked(meetingView).mockResolvedValue(READY);
  vi.mocked(waitMeeting).mockImplementation(never);
  vi.mocked(allowAgents).mockResolvedValue();
});

afterEach(() => {
  vi.resetAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

function open() {
  const memory = memoryLocation({ path: "/agents", record: true });
  const view = render(
    <Router hook={memory.hook}>
      <main>
        <AgentsPage />
      </main>
    </Router>,
  );
  return { memory, view };
}

const theSwitch = () =>
  screen.findByRole("switch", { name: "Let agents work with Garden" });

test("switched off, the page shows only the switch and what it means", async () => {
  vi.mocked(meetingView).mockResolvedValue({ ...READY, allowed: false });
  open();

  const control = await theSwitch();
  expect(control.getAttribute("aria-checked")).toBe("false");
  expect(screen.getByText(/goes to the AI service/)).toBeDefined();
  expect(screen.queryByRole("heading", { level: 2 })).toBeNull();
  expect(await axeViolations()).toEqual([]);
});

test("switching on names the shown project and shows how to connect", async () => {
  vi.mocked(meetingView)
    .mockResolvedValueOnce({ ...READY, allowed: false })
    .mockResolvedValue(READY);
  open();

  fireEvent.click(await theSwitch());
  expect(allowAgents).toHaveBeenCalledWith("p1", true);
  expect(
    await screen.findByRole("heading", { name: "Connect an agent" }),
  ).toBeDefined();
  expect((await theSwitch()).getAttribute("aria-checked")).toBe("true");
  expect(screen.getByText(/No agent is connected/)).toBeDefined();
  expect(await axeViolations()).toEqual([]);
});

test("an older answer that arrives late does not undo the switch", async () => {
  let wake: (revision: number) => void = () => {};
  vi.mocked(waitMeeting).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        wake = resolve;
      }),
  );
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

test("an agent that connects or works shows up without a reload", async () => {
  let wake: (revision: number) => void = () => {};
  vi.mocked(waitMeeting).mockImplementation(
    () =>
      new Promise((resolve) => {
        wake = resolve;
      }),
  );
  open();
  await screen.findByText(/No agent is connected/);
  expect(waitMeeting).toHaveBeenLastCalledWith(1);

  const change = async (agents: MeetingAgent[], revision: number) => {
    vi.mocked(meetingView).mockResolvedValue({ ...READY, agents, revision });
    await act(async () => {
      wake(revision);
      await Promise.resolve();
    });
  };
  await change([CODEX], 2);
  const list = await screen.findByRole("list");
  expect(within(list).getByRole("listitem").textContent).toBe(
    "Codex 0.167.0Connected 5 minutes ago",
  );
  await waitFor(() => {
    expect(waitMeeting).toHaveBeenLastCalledWith(2);
  });

  const now = Date.now();
  await change(
    [
      { ...CODEX, lastTool: "read_note", lastMs: now },
      { ...CODEX, id: 2, lastTool: "odd_tool", lastMs: now - 2 * 60000 },
    ],
    3,
  );
  expect(await screen.findByText("Read a note, this minute")).toBeDefined();
  expect(screen.getByText("odd_tool, 2 minutes ago")).toBeDefined();
  expect(await axeViolations()).toEqual([]);
});

test("the text for each program can be copied, and a failure says what to do", async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>();
  writeText.mockResolvedValue();
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  open();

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
  expect(screen.queryByRole("button", { name: /^Copy/ })).toBeNull();
});

test("without a project the page leads to Projects and waits for nothing", async () => {
  vi.mocked(meetingView).mockResolvedValue({ state: "noProject" });
  const { memory } = open();
  fireEvent.click(
    await screen.findByRole("button", { name: "Go to Projects" }),
  );
  expect(memory.history).toEqual(["/agents", "/projects"]);
  expect(waitMeeting).not.toHaveBeenCalled();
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
  vi.mocked(waitMeeting).mockRejectedValueOnce(new Error("gone"));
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
