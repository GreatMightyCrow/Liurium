import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import {
  getCurrentProject,
  type SessionInfo,
  sessionList,
  waitSessions,
} from "../../lib/ipc/commands";
import { useWaiting } from "./useWaiting";

vi.mock("../../lib/ipc/commands", () => ({
  getCurrentProject: vi.fn(),
  sessionList: vi.fn(),
  waitSessions: vi.fn(),
}));

const info = (phase: SessionInfo["phase"]): SessionInfo => ({
  id: 1,
  title: "One",
  phase,
  level: "editWithApproval",
  sinceMs: 0,
  endedMs: null,
});

let wake: () => void;

beforeEach(() => {
  vi.resetAllMocks();
  wake = () => undefined;
  vi.mocked(getCurrentProject).mockResolvedValue({
    state: "open",
    project: {
      id: "p1",
      name: "Garden",
      folder: "D:/garden",
      readOnly: false,
      syncedBy: null,
    },
  });
  vi.mocked(waitSessions).mockImplementation(
    () =>
      new Promise((resolve) => {
        wake = () => {
          resolve(2);
        };
      }),
  );
});

test("a session's question marks the sidebar until it is answered", async () => {
  vi.mocked(sessionList)
    .mockResolvedValueOnce({ sessions: [info("waiting")], revision: 1 })
    .mockResolvedValue({ sessions: [info("running")], revision: 2 });
  const { result } = renderHook(() => useWaiting());
  await waitFor(() => {
    expect(result.current).toBe(true);
  });
  expect(sessionList).toHaveBeenCalledWith("p1");

  act(() => {
    wake();
  });

  await waitFor(() => {
    expect(result.current).toBe(false);
  });
});

test("a project opened later is seen as soon as one of its sessions asks", async () => {
  const opened = await getCurrentProject();
  vi.mocked(getCurrentProject)
    .mockResolvedValueOnce({ state: "none" })
    .mockResolvedValue(opened);
  vi.mocked(sessionList).mockResolvedValue({
    sessions: [info("waiting")],
    revision: 2,
  });
  const { result } = renderHook(() => useWaiting());
  await waitFor(() => {
    expect(waitSessions).toHaveBeenCalledWith(0);
  });
  expect(result.current).toBe(false);
  expect(sessionList).not.toHaveBeenCalled();

  // The session's start and its question wake the waiting call, not a timer.
  act(() => {
    wake();
  });

  await waitFor(() => {
    expect(result.current).toBe(true);
  });
  expect(waitSessions).toHaveBeenLastCalledWith(2);
});
