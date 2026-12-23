import type {
  AgentAvailability,
  SessionEntry,
  SessionInfo,
  SessionLook,
  SessionPhase,
} from "../../lib/ipc/commands";

// Sessions started in Liurium, in the words of the app (M5-007).

export const phaseNames: Record<SessionPhase, string> = {
  starting: "Starting",
  running: "Answering",
  waiting: "Waiting for you",
  yourTurn: "Your turn",
  stopping: "Stopping",
  stopped: "Stopped",
  finished: "Ended",
  noStart: "Did not start",
  crashed: "Ended unexpectedly",
  failed: "Failed",
  notAsAsked: "Stopped by Liurium",
};

/** Why a session is over; `null` while it is not. */
export const endings: Record<SessionPhase, string | null> = {
  starting: null,
  running: null,
  waiting: null,
  yourTurn: null,
  stopping: null,
  stopped: "You stopped this session.",
  finished: "Claude Code ended this session.",
  noStart: "Claude Code did not start in time, so Liurium stopped it.",
  crashed: "Claude Code ended unexpectedly.",
  failed: "Claude Code reported an error and ended.",
  notAsAsked:
    "Claude Code did not run the way Liurium started it, so Liurium stopped it.",
};

export const missing: Record<AgentAvailability, string | null> = {
  ready: null,
  notInstalled:
    "Claude Code was not found on this computer. Install it, or choose its program in Settings under Agents.",
  tooOld:
    "This version of Claude Code is too old for Liurium. Update it, then check again.",
  notSignedIn:
    "Claude Code is not signed in. Run claude in a terminal and sign in there, then check again.",
  checkFailed:
    "Claude Code did not answer as expected. Check again, or choose another program in Settings under Agents.",
};

const done: Record<SessionLook, string> = {
  read: "Read",
  list: "Listed",
  search: "Searched for",
};
const notDone: Record<SessionLook, string> = {
  read: "Could not read",
  list: "Could not list",
  search: "Could not search for",
};

export type Looked = Extract<SessionEntry, { what: "looked" }>;

export function lookWords({ look, outcome }: Looked): string {
  switch (outcome) {
    case "done":
      return done[look];
    case "failed":
      return notDone[look];
    case "refused":
      return "Refused";
  }
}

/** What was looked at; a list without a path is of the project itself. */
export function lookTarget({ look, target }: Looked): string {
  const top = look === "list" && ["", ".", "./", "/"].includes(target.trim());
  return top ? "the project’s folder" : target;
}

/** Whole minutes; a session that ended keeps the time it took. */
export function runningTime(
  { sinceMs, endedMs }: SessionInfo,
  now: Date,
): string {
  const minutes = Math.floor(((endedMs ?? now.getTime()) - sinceMs) / 60000);
  if (minutes < 1) {
    return "Under 1 min";
  }
  const hours = Math.floor(minutes / 60);
  return hours === 0
    ? `${String(minutes)} min`
    : `${String(hours)} h ${String(minutes % 60)} min`;
}

export type SessionItem =
  | { kind: "entry"; key: number; entry: Exclude<SessionEntry, Looked> }
  | { kind: "looks"; key: number; looks: Looked[] };

/** What the agent looked at in a row stands together. `first` is the number of the first
 *  entry, so the keys stay when the oldest ones go. */
export function sessionItems(
  entries: readonly SessionEntry[],
  first: number,
): SessionItem[] {
  const items: SessionItem[] = [];
  entries.forEach((entry, index) => {
    const last = items[items.length - 1] as SessionItem | undefined;
    if (entry.what !== "looked") {
      items.push({ kind: "entry", key: first + index, entry });
    } else if (last?.kind === "looks") {
      last.looks.push(entry);
    } else {
      items.push({ kind: "looks", key: first + index, looks: [entry] });
    }
  });
  return items;
}
