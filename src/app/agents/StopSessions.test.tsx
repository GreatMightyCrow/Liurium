import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { stopSessions } from "../../lib/ipc/commands";
import { CommandFailure } from "../../lib/ipc/errors";
import { axeViolations } from "../../test/axe";
import { useLeaveProject } from "./leaveProject";
import { StopSessions } from "./StopSessions";

vi.mock("../../lib/ipc/commands", () => ({ stopSessions: vi.fn() }));

const stopMock = vi.mocked(stopSessions);
const action = vi.fn<() => Promise<string>>();
const result = vi.fn<(result: string | null) => void>();
const failure = vi.fn<(reason: unknown) => void>();

const refused = new CommandFailure("open_project", { kind: "sessionsRunning" });

function Page() {
  const leave = useLeaveProject();
  return (
    <button
      type="button"
      onClick={() => {
        leave(action).then(result, failure);
      }}
    >
      Open other project
    </button>
  );
}

function openOther() {
  render(
    <StopSessions>
      <Page />
    </StopSessions>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Open other project" }));
}

beforeEach(() => {
  vi.resetAllMocks();
  stopMock.mockResolvedValue(undefined);
});

test("without open sessions nothing is asked", async () => {
  action.mockResolvedValue("opened");
  openOther();
  await waitFor(() => {
    expect(result).toHaveBeenCalledWith("opened");
  });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(stopMock).not.toHaveBeenCalled();
});

test("another failure reaches the page without a question", async () => {
  const other = new CommandFailure("open_project", { kind: "notFound" });
  action.mockRejectedValue(other);
  openOther();
  await waitFor(() => {
    expect(failure).toHaveBeenCalledWith(other);
  });
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("nothing is stopped before the user agreed; then it goes on", async () => {
  action.mockRejectedValueOnce(refused).mockResolvedValueOnce("opened");
  openOther();

  await screen.findByRole("dialog", { name: "Stop agent sessions?" });
  expect(stopMock).not.toHaveBeenCalled();
  expect(action).toHaveBeenCalledTimes(1);
  expect(await axeViolations()).toEqual([]);

  fireEvent.click(
    screen.getByRole("button", { name: "Stop sessions and continue" }),
  );
  await waitFor(() => {
    expect(result).toHaveBeenCalledWith("opened");
  });
  expect(stopMock).toHaveBeenCalledTimes(1);
  expect(stopMock.mock.invocationCallOrder[0]).toBeLessThan(
    action.mock.invocationCallOrder[1] ?? 0,
  );
  await waitFor(() => {
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

test("Cancel lets the sessions go on and changes nothing", async () => {
  action.mockRejectedValue(refused);
  openOther();
  await screen.findByRole("dialog");

  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

  await waitFor(() => {
    expect(result).toHaveBeenCalledWith(null);
  });
  expect(stopMock).not.toHaveBeenCalled();
  expect(action).toHaveBeenCalledTimes(1);
});

test("sessions that do not end leave the project as it is", async () => {
  action.mockRejectedValue(refused);
  stopMock.mockRejectedValue(refused);
  openOther();
  await screen.findByRole("dialog");

  fireEvent.click(
    screen.getByRole("button", { name: "Stop sessions and continue" }),
  );

  await waitFor(() => {
    expect(failure).toHaveBeenCalledWith(refused);
  });
  expect(action).toHaveBeenCalledTimes(1);
});
