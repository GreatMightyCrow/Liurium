import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import {
  type SessionEntry,
  type SessionInfo,
  sessionList,
  type SessionView,
  sessionView,
  waitSessions,
} from "../../lib/ipc/commands";
import { CommandFailure } from "../../lib/ipc/errors";
import { MOST_ENTRIES, useSession, useSessions } from "./useSessions";

vi.mock("../../lib/ipc/commands", () => ({
  sessionList: vi.fn(),
  sessionView: vi.fn(),
  waitSessions: vi.fn(),
}));

const listMock = vi.mocked(sessionList);
const viewMock = vi.mocked(sessionView);
const waitMock = vi.mocked(waitSessions);

const info: SessionInfo = {
  id: 1,
  title: "Why?",
  phase: "running",
  level: "readOnly",
  sinceMs: 0,
  endedMs: null,
};
const said = (text: string): SessionEntry => ({
  what: "agent",
  text,
  cut: false,
});
const view = (
  seen: number,
  entries: SessionEntry[],
  dropped = 0,
): SessionView => ({
  info,
  entries,
  seen,
  dropped,
  questions: [],
  changed: [],
});

beforeEach(() => {
  vi.resetAllMocks();
  waitMock.mockReturnValue(new Promise(() => undefined));
});

afterEach(() => {
  vi.useRealTimers();
});

test("the list is read again once Rust says that something changed", async () => {
  let changed: (revision: number) => void = () => undefined;
  waitMock.mockReturnValueOnce(
    new Promise((resolve) => {
      changed = resolve;
    }),
  );
  listMock
    .mockResolvedValueOnce({ sessions: [], revision: 3 })
    .mockResolvedValueOnce({ sessions: [info], revision: 4 });
  const { result } = renderHook(() => useSessions("p1"));
  await waitFor(() => {
    expect(result.current.sessions).toEqual([]);
  });
  expect(waitMock).toHaveBeenCalledWith(3);

  act(() => {
    changed(4);
  });

  await waitFor(() => {
    expect(result.current.sessions).toEqual([info]);
  });
  expect(result.current.revision).toBe(4);
  expect(listMock).toHaveBeenCalledWith("p1");
});

test("a failed list keeps what was read and tries again", async () => {
  vi.useFakeTimers();
  const locked = new CommandFailure("session_list", { kind: "locked" });
  listMock
    .mockRejectedValueOnce(locked)
    .mockResolvedValueOnce({ sessions: [info], revision: 1 })
    .mockRejectedValueOnce(locked)
    .mockResolvedValue({ sessions: [], revision: 2 });
  waitMock.mockResolvedValueOnce(2);
  const { result } = renderHook(() => useSessions("p1"));
  await act(() => vi.advanceTimersByTimeAsync(0));
  expect(result.current.error).toEqual({ kind: "locked" });
  expect(result.current.sessions).toBeNull();

  // Read, then told of a change, which cannot be read.
  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(result.current.error).toEqual({ kind: "locked" });
  expect(result.current.sessions).toEqual([info]);

  await act(() => vi.advanceTimersByTimeAsync(5000));
  expect(result.current.error).toBeNull();
  expect(result.current.sessions).toEqual([]);
});

test("leaving the page ends the waiting", async () => {
  let changed: (revision: number) => void = () => undefined;
  waitMock.mockReturnValueOnce(
    new Promise((resolve) => {
      changed = resolve;
    }),
  );
  listMock.mockResolvedValue({ sessions: [], revision: 3 });
  const { unmount } = renderHook(() => useSessions("p1"));
  await waitFor(() => {
    expect(waitMock).toHaveBeenCalledTimes(1);
  });

  unmount();
  await act(async () => {
    changed(4);
    await Promise.resolve();
  });

  expect(listMock).toHaveBeenCalledTimes(1);
});

test("a session asks only for what is new and shows nothing twice", async () => {
  viewMock
    .mockResolvedValueOnce(view(2, [said("one"), said("two")]))
    .mockResolvedValueOnce(view(3, [said("three")]));
  const { result, rerender } = renderHook(
    ({ revision }) => useSession(1, revision),
    { initialProps: { revision: 1 } },
  );
  await waitFor(() => {
    expect(result.current.talk?.entries).toHaveLength(2);
  });

  rerender({ revision: 2 });

  await waitFor(() => {
    expect(result.current.talk?.entries).toEqual([
      said("one"),
      said("two"),
      said("three"),
    ]);
  });
  expect(viewMock.mock.calls).toEqual([
    [1, 0],
    [1, 2],
  ]);
  expect(result.current.talk?.cut).toBe(false);
});

test("changes during a question lead to one more, not to the same one again", async () => {
  let first: (view: SessionView) => void = () => undefined;
  viewMock
    .mockReturnValueOnce(
      new Promise((resolve) => {
        first = resolve;
      }),
    )
    .mockResolvedValueOnce(view(2, [said("two")]));
  const { result, rerender } = renderHook(
    ({ revision }) => useSession(1, revision),
    { initialProps: { revision: 1 } },
  );
  rerender({ revision: 2 });
  rerender({ revision: 3 });
  expect(viewMock).toHaveBeenCalledTimes(1);

  act(() => {
    first(view(1, [said("one")]));
  });

  await waitFor(() => {
    expect(result.current.talk?.entries).toEqual([said("one"), said("two")]);
  });
  expect(viewMock.mock.calls).toEqual([
    [1, 0],
    [1, 1],
  ]);
});

test("a beginning that is gone is said, and the page keeps no more than Rust", async () => {
  viewMock.mockResolvedValueOnce(view(9, [said("late")], 8));
  const gone = renderHook(() => useSession(1, 1));
  await waitFor(() => {
    expect(gone.result.current.talk?.cut).toBe(true);
  });

  const many = Array.from({ length: MOST_ENTRIES }, (_, n) => said(String(n)));
  viewMock
    .mockResolvedValueOnce(view(MOST_ENTRIES, many))
    .mockResolvedValueOnce(view(MOST_ENTRIES + 1, [said("last")]));
  const long = renderHook(({ revision }) => useSession(1, revision), {
    initialProps: { revision: 1 },
  });
  await waitFor(() => {
    expect(long.result.current.talk?.cut).toBe(false);
  });
  long.rerender({ revision: 2 });
  await waitFor(() => {
    expect(long.result.current.talk?.cut).toBe(true);
  });
  expect(long.result.current.talk?.entries).toHaveLength(MOST_ENTRIES);
  expect(long.result.current.talk?.entries[MOST_ENTRIES - 1]).toEqual(
    said("last"),
  );
});

test("a failed question keeps what was read and can be asked again", async () => {
  viewMock
    .mockResolvedValueOnce(view(1, [said("one")]))
    .mockRejectedValueOnce(
      new CommandFailure("session_view", { kind: "notFound" }),
    )
    .mockResolvedValueOnce(view(2, [said("two")]));
  const { result, rerender } = renderHook(
    ({ revision }) => useSession(1, revision),
    { initialProps: { revision: 1 } },
  );
  await waitFor(() => {
    expect(result.current.talk?.entries).toHaveLength(1);
  });
  rerender({ revision: 2 });
  await waitFor(() => {
    expect(result.current.error).toEqual({ kind: "notFound" });
  });
  expect(result.current.talk?.entries).toHaveLength(1);

  act(() => {
    result.current.reload();
  });

  await waitFor(() => {
    expect(result.current.talk?.entries).toHaveLength(2);
  });
  expect(result.current.error).toBeNull();
});
