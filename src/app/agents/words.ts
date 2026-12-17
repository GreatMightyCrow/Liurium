import type {
  AgentChange,
  Post,
  PostKind,
  Thread,
} from "../../lib/ipc/commands";

// What agents did, in the words of the app (M5-014). Names, titles and texts come from
// agents and are only ever shown as plain text.

/** What an agent did last, by the tool it used. */
export const toolNames: Partial<Record<string, string>> = {
  project_info: "Looked at the project",
  list_tasks: "Listed the tasks",
  read_task: "Read a task",
  list_notes: "Listed the notes",
  read_note: "Read a note",
  search_notes: "Searched the notes",
  note_links: "Followed a note’s links",
  list_tags: "Listed the tags",
  create_note: "Added a note",
  change_note: "Changed a note",
  move_note: "Moved a note",
  trash_note: "Moved a note to the trash",
  create_task: "Added a task",
  change_task: "Changed a task",
  move_task: "Moved a task",
  trash_task: "Moved a task to the trash",
  restore_task: "Restored a task",
  create_column: "Added a column",
  rename_column: "Renamed a column",
  move_column: "Moved a column",
  delete_column: "Deleted a column",
  take_task: "Took a task",
  give_back_task: "Gave back its task",
  set_activity: "Said what it is doing",
  write_post: "Wrote a post",
  read_posts: "Read the posts",
  wait_for_news: "Waits for posts",
};

/** What an agent changed: what comes before, between and after the names. In a task's
 *  own thread the task needs no name. */
export function changeWords(
  change: AgentChange,
  inThread: boolean,
): readonly (string | { name: string })[] {
  const subject = inThread ? "this task" : { name: change.subject };
  const target = { name: change.target ?? "" };
  switch (change.what) {
    case "added":
      return ["added", subject, "to", target];
    case "changed":
      return ["changed", subject];
    case "moved":
      return ["moved", subject, "to", target];
    case "trashed":
      return ["moved", subject, "to the trash"];
    case "restored":
      return ["restored", subject];
    case "took":
      return ["took", subject];
    case "gaveBack":
      return ["gave back", subject];
    case "columnAdded":
      return ["added the column", subject];
    case "columnRenamed":
      return ["renamed the column", subject, "to", target];
    case "columnMoved":
      return ["moved the column", subject];
    case "columnDeleted":
      return ["deleted the column", subject];
    case "noteAdded":
      return ["added the note", subject];
    case "noteChanged":
      return ["changed the note", subject];
    case "noteMoved":
      return ["moved the note", subject, "to", target];
    case "noteTrashed":
      return ["moved the note", subject, "to the trash"];
  }
}

/** Where a thread's task is. */
export function taskState({ column, inTrash }: Thread): string {
  return inTrash ? "In the trash" : (column ?? "Deleted");
}

export function threadSize({ posts }: Thread): string {
  return posts === 0
    ? "No posts yet"
    : `${String(posts)} ${posts === 1 ? "post" : "posts"}`;
}

const tones = ["blue", "violet", "cyan", "plain"] as const;

/** An agent's tile: two letters and a tone, always the same for a name. The name stands
 *  beside it, so two agents that share a tone can still be told apart. */
export function agentMark(name: string): {
  letters: string;
  tone: (typeof tones)[number];
} {
  const words = name.split(/[\s_-]+/).filter((word) => word !== "");
  // "Codex 2" is the second Codex here.
  const number = words.length > 1 ? Number(words[words.length - 1]) : NaN;
  const counted = Number.isInteger(number) && number > 1;
  const first = Array.from(words.length === 0 ? "?" : words[0]);
  const end = counted
    ? String(number)
    : words.length > 1
      ? Array.from(words[1])[0]
      : first.slice(1).slice(-1).join("");
  const family = /^claude/i.test(name)
    ? 0
    : /^codex/i.test(name)
      ? 1
      : 2 + (first.length % 2);
  return {
    letters: (first[0] + end).toUpperCase().slice(0, 3),
    tone: tones[(family + (counted ? (number - 1) * 2 : 0)) % tones.length],
  };
}

/** A plain comment is not worth a label. */
export const kindNames: Record<PostKind, string | null> = {
  comment: null,
  review: "Review",
  handover: "Handover",
};

export function writerName(post: Post): string {
  switch (post.author) {
    case "you":
      return "You";
    case "otherUser":
      return "Another user, unconfirmed";
    case "agent":
      return post.writer;
  }
}

const time = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });
const dayAndTime = new Intl.DateTimeFormat(undefined, {
  day: "numeric",
  month: "short",
  hour: "numeric",
  minute: "2-digit",
});
const full = new Intl.DateTimeFormat(undefined, {
  dateStyle: "full",
  timeStyle: "short",
});

/** Only the time for today, the day with it for anything before. */
export function clock(atMs: number, now: Date): string {
  const at = new Date(atMs);
  return at.toDateString() === now.toDateString()
    ? time.format(at)
    : dayAndTime.format(at);
}

export function fullTime(atMs: number): string {
  return full.format(new Date(atMs));
}
