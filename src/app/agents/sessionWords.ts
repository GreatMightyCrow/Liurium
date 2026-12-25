import type {
  AgentAvailability,
  SessionAnswer,
  SessionEntry,
  SessionInfo,
  SessionLevel,
  SessionLook,
  SessionPhase,
  SessionRefusal,
  SessionWritten,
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

/** Lowest first; a running session can only go down this list (Agent Threat Model). */
export const levels: readonly SessionLevel[] = [
  "readOnly",
  "editWithApproval",
  "editFreely",
];

export const levelNames: Record<SessionLevel, string> = {
  readOnly: "Read only",
  editWithApproval: "Edit with approval",
  editFreely: "Edit freely",
};

export const levelMeanings: Record<SessionLevel, string> = {
  readOnly: "Reads, lists and searches files. Changes nothing.",
  editWithApproval: "Asks you before every change and shows it whole.",
  editFreely:
    "Changes files without asking. Still asks for files that run programs by themselves. Every change is listed and can be restored.",
};

/** How a change to a file ended, before its path. */
export const writtenWords: Record<SessionWritten, string> = {
  created: "Created",
  changed: "Changed",
  changedMeanwhile: "Not changed, as the file changed meanwhile:",
  unsaved: "Not changed, as it has unsaved text in Liurium:",
  refused: "Refused to change",
  failed: "Could not change",
};

/** Why a call was refused without asking, after the path. */
export const refusalWords: Record<SessionRefusal, string> = {
  unknownTool: "Liurium does not know this tool.",
  level: "Not allowed at this session’s level.",
  tooLarge: "Too large for one change.",
};

/** The user's answer, before the path. */
export const answerWords: Record<SessionAnswer, string> = {
  yes: "You allowed the change to",
  yesForFile: "You allowed changes for this session to",
  no: "You said no to the change to",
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

type Asked = Extract<SessionEntry, { what: "asked" }>;
export type Answered = Extract<
  SessionEntry,
  { what: "answered" | "unanswered" }
>;

export type SessionItem =
  | {
      kind: "entry";
      key: number;
      entry: Exclude<SessionEntry, Looked | Asked | Answered>;
    }
  | { kind: "looks"; key: number; looks: Looked[] }
  /** `target` is `null` when the question went with the oldest entries. */
  | { kind: "answer"; key: number; entry: Answered; target: string | null };

/** What the agent looked at in a row stands together. An open question shows as its card,
 *  so only its answer stands in the text, with the file it was about. `first` is the
 *  number of the first entry, so the keys stay when the oldest ones go. */
export function sessionItems(
  entries: readonly SessionEntry[],
  first: number,
): SessionItem[] {
  const items: SessionItem[] = [];
  const asked = new Map<number, string>();
  entries.forEach((entry, index) => {
    const last = items[items.length - 1] as SessionItem | undefined;
    if (entry.what === "asked") {
      asked.set(entry.question, entry.target);
    } else if (entry.what === "answered" || entry.what === "unanswered") {
      items.push({
        kind: "answer",
        key: first + index,
        entry,
        target: asked.get(entry.question) ?? null,
      });
    } else if (entry.what !== "looked") {
      items.push({ kind: "entry", key: first + index, entry });
    } else if (last?.kind === "looks") {
      last.looks.push(entry);
    } else {
      items.push({ kind: "looks", key: first + index, looks: [entry] });
    }
  });
  return items;
}
