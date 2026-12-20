import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import {
  agentProgram,
  blockedPaths,
  blockPath,
  chooseAgentProgram,
  forgetAgentProgram,
  getCurrentProject,
  unblockPath,
} from "../lib/ipc/commands";
import { CommandFailure } from "../lib/ipc/errors";
import { axeViolations } from "../test/axe";
import { AgentSettings } from "./AgentSettings";

vi.mock("../lib/ipc/commands", () => ({
  agentProgram: vi.fn(),
  blockedPaths: vi.fn(),
  blockPath: vi.fn(),
  chooseAgentProgram: vi.fn(),
  forgetAgentProgram: vi.fn(),
  getCurrentProject: vi.fn(),
  unblockPath: vi.fn(),
}));

const usual = {
  path: String.raw`C:\Users\you\.local\bin\claude.exe`,
  chosen: false,
};
const picked = { path: String.raw`D:\Tools\claude.exe`, chosen: true };
const always = [".git", ".env", "*.pem"];

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(agentProgram).mockResolvedValue(usual);
  vi.mocked(getCurrentProject).mockResolvedValue({
    state: "open",
    project: {
      id: "p1",
      name: "harbor-api",
      folder: String.raw`D:\Code\harbor-api`,
      readOnly: false,
      syncedBy: null,
    },
  });
  vi.mocked(blockedPaths).mockResolvedValue({ always, own: ["notes/private"] });
});

test("shows the program, the fixed names and the project's own entries", async () => {
  render(<AgentSettings />);
  await screen.findByText(usual.path);
  expect(screen.getByText(".git, .env, *.pem")).toBeDefined();
  expect(screen.getByText("notes/private")).toBeDefined();
  expect(blockedPaths).toHaveBeenCalledWith("p1");
  expect(
    screen.queryByRole("button", { name: "Use the usual place" }),
  ).toBeNull();
  expect(await axeViolations()).toEqual([]);
});

test("a program is picked in Rust's dialog and can be given back", async () => {
  vi.mocked(chooseAgentProgram).mockResolvedValue(picked);
  vi.mocked(forgetAgentProgram).mockResolvedValue(usual);
  render(<AgentSettings />);
  fireEvent.click(
    await screen.findByRole("button", { name: "Choose program…" }),
  );
  await screen.findByText(picked.path);
  expect(chooseAgentProgram).toHaveBeenCalledWith();

  fireEvent.click(screen.getByRole("button", { name: "Use the usual place" }));
  await screen.findByText(usual.path);
});

test("a canceled dialog changes nothing, an unsuitable file says why", async () => {
  vi.mocked(chooseAgentProgram)
    .mockResolvedValueOnce(null)
    .mockRejectedValueOnce(
      new CommandFailure("choose_agent_program", { kind: "unsuitableProgram" }),
    );
  render(<AgentSettings />);
  const choose = await screen.findByRole<HTMLButtonElement>("button", {
    name: "Choose program…",
  });
  fireEvent.click(choose);
  await waitFor(() => {
    expect(choose.disabled).toBe(false);
  });
  expect(screen.getByText(usual.path)).toBeDefined();
  expect(screen.queryByRole("alert")).toBeNull();

  fireEvent.click(choose);
  expect((await screen.findByRole("alert")).textContent).toContain(
    "outside the open project",
  );
  expect(screen.getByText(usual.path)).toBeDefined();
});

test("own entries are added and taken back", async () => {
  vi.mocked(blockPath).mockResolvedValue({
    always,
    own: ["deploy", "notes/private"],
  });
  vi.mocked(unblockPath).mockResolvedValue({ always, own: ["deploy"] });
  render(<AgentSettings />);
  const field = await screen.findByRole<HTMLInputElement>("textbox");
  const add = screen.getByRole<HTMLButtonElement>("button", { name: "Add" });
  expect(add.disabled).toBe(true);

  fireEvent.change(field, { target: { value: " deploy " } });
  fireEvent.click(add);
  await screen.findByText("deploy");
  expect(blockPath).toHaveBeenCalledWith("p1", "deploy");
  expect(field.value).toBe("");

  fireEvent.click(
    screen.getByRole("button", {
      name: "Remove notes/private",
    }),
  );
  await waitFor(() => {
    expect(screen.queryByText("notes/private")).toBeNull();
  });
  expect(unblockPath).toHaveBeenCalledWith("p1", "notes/private");
});

test("a path that is not there is not taken for protection", async () => {
  vi.mocked(blockPath).mockRejectedValue(
    new CommandFailure("block_path", { kind: "notFound" }),
  );
  render(<AgentSettings />);
  const field = await screen.findByRole<HTMLInputElement>("textbox");
  fireEvent.change(field, { target: { value: "notes/privat" } });
  fireEvent.click(screen.getByRole("button", { name: "Add" }));

  await screen.findByText("There is no such file or folder in the project.");
  expect(field.value).toBe("notes/privat");
  expect(field.getAttribute("aria-invalid")).toBe("true");
});

test("without an open project only the program is there", async () => {
  vi.mocked(getCurrentProject).mockResolvedValue({ state: "none" });
  render(<AgentSettings />);
  await screen.findByText(/Open a project to see/);
  expect(screen.queryByRole("textbox")).toBeNull();
  expect(blockedPaths).not.toHaveBeenCalled();
});

test("settings that cannot be read say why", async () => {
  vi.mocked(agentProgram).mockRejectedValue(
    new CommandFailure("agent_program", { kind: "locked" }),
  );
  render(<AgentSettings />);
  await screen.findByText("Agent settings could not be loaded");
});
