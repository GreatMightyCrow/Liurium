import type {
  AgentChange,
  ChatRoom,
  Post,
  Thread,
} from "../../lib/ipc/commands";

// What the page holds of the chat or of one thread (M5-014). Posts are never changed
// or removed, so parts that were read at different times fit together by their ids.

export interface Conversation {
  /** Oldest first. */
  posts: Post[];
  /** There are posts before these. */
  earlier: boolean;
  /** Newest first. */
  changes: AgentChange[];
  /** Where something happened last comes first. Empty in a thread. */
  threads: Thread[];
}

/** What stands in the log, in the order it happened. */
export type LogItem = { key: string } & (
  | { kind: "post"; post: Post }
  | { kind: "change"; change: AgentChange }
  | { kind: "thread"; thread: Thread }
);

type Numbered = readonly { id: number }[];

/** Ids start at 1; 0 stands for none. */
export function firstId(items: Numbered): number {
  return items.length === 0 ? 0 : items[0].id;
}

export function lastId(items: Numbered): number {
  return items.length === 0 ? 0 : items[items.length - 1].id;
}

/** The conversation after the newest part was read again. */
export function withNewest(
  known: Conversation | null,
  room: ChatRoom,
): Conversation {
  if (known === null) {
    return room;
  }
  const changes =
    firstId(room.changes) > firstId(known.changes)
      ? room.changes
      : known.changes;
  const threads =
    latest(room.threads) >= latest(known.threads)
      ? room.threads
      : known.threads;
  const last = lastId(known.posts);
  // Nothing new, or an answer that was overtaken by a newer one.
  if (lastId(room.posts) <= last) {
    return { ...known, changes, threads };
  }
  const first = firstId(room.posts);
  const before = known.posts.filter((post) => post.id < first);
  // So many are new that some between may be missing: go on from the new ones.
  const gap = last < first && room.earlier;
  return before.length === 0 || gap
    ? { ...room, changes, threads }
    : {
        posts: [...before, ...room.posts],
        earlier: known.earlier,
        changes,
        threads,
      };
}

function latest(threads: readonly Thread[]): number {
  return threads.length === 0 ? 0 : threads[0].lastMs;
}

/** Posts, changes and the places where threads began, as one list. What is older than
 *  the first post comes with the earlier posts. */
export function logItems({
  posts,
  earlier,
  changes,
  threads,
}: Conversation): LogItem[] {
  // Posts stay in their own order even if the clock was set back between two of them.
  let time = 0;
  const all: { at: number; item: LogItem }[] = posts.map((post) => {
    time = Math.max(time, post.atMs);
    return {
      at: time,
      item: { kind: "post", key: `post-${String(post.id)}`, post },
    };
  });
  const from = earlier && posts.length > 0 ? posts[0].atMs : 0;
  for (const thread of threads) {
    if (thread.startedMs >= from) {
      all.push({
        at: thread.startedMs,
        item: { kind: "thread", key: `thread-${thread.task.id}`, thread },
      });
    }
  }
  for (const change of [...changes].reverse()) {
    if (change.atMs >= from) {
      all.push({
        at: change.atMs,
        item: { kind: "change", key: `change-${String(change.id)}`, change },
      });
    }
  }
  // Keeps the order of those with the same time.
  return all.sort((a, b) => a.at - b.at).map(({ item }) => item);
}

/** The conversation after a part before its first post was read. */
export function withEarlier(known: Conversation, room: ChatRoom): Conversation {
  const first = firstId(known.posts);
  const before = room.posts.filter((post) => post.id < first);
  return {
    ...known,
    posts: [...before, ...known.posts],
    earlier: room.earlier,
  };
}
