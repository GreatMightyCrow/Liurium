import {
  type Board,
  getCurrentProject,
  taskBoard,
} from "../../lib/ipc/commands";
import { CommandFailure } from "../../lib/ipc/errors";

export type BoardView =
  { state: "noProject" } | { state: "ready"; board: Board; project: string };

/** The open project's board, and its name, for the task widgets and the day line;
 *  a project that cannot be reached fails like a command, so the widget shows why. */
export async function loadBoard(): Promise<BoardView> {
  const current = await getCurrentProject();
  if (current.state === "none") {
    return { state: "noProject" };
  }
  if (current.state === "unavailable") {
    throw new CommandFailure("current_project", current.error);
  }
  return {
    state: "ready",
    board: await taskBoard(),
    project: current.project.name,
  };
}
