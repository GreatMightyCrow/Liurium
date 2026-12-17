import { expect, test } from "vitest";
import type {
  AgentChange,
  ChatRoom,
  Post,
  Thread,
} from "../../lib/ipc/commands";
import {
  type Conversation,
  logItems,
  withEarlier,
  withNewest,
} from "./conversation";

function post(id: number): Post {
  return {
    id,
    atMs: id,
    author: "agent",
    writer: "Codex",
    kind: "comment",
    text: String(id),
    task: null,
  };
}

function change(id: number): AgentChange {
  return {
    id,
    atMs: id,
    agent: "Codex",
    what: "added",
    task: "t",
    subject: "Dig",
    target: "To do",
    canRestore: false,
  };
}

/** The posts from `first` to `last`, as Rust hands them out. */
function room(
  first: number,
  last: number,
  changes: AgentChange[] = [],
  threads: Thread[] = [],
) {
  const posts: Post[] = [];
  for (let id = first; id <= last; id += 1) {
    posts.push(post(id));
  }
  return { posts, earlier: first > 1, changes, threads } satisfies ChatRoom;
}

function thread(id: string, startedMs: number, lastMs = startedMs): Thread {
  return {
    task: { id, title: id },
    column: "Doing",
    inTrash: false,
    agents: ["Codex"],
    posts: 1,
    startedMs,
    lastMs,
  };
}

const ids = (conversation: Conversation) =>
  conversation.posts.map((one) => one.id);

test("new posts join those already shown, once each", () => {
  const known = withEarlier(withNewest(null, room(5, 8)), room(1, 4));
  const next = withNewest(known, room(6, 10));
  expect(ids(next)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
  expect(next.earlier).toBe(false);
});

test("the first posts of all show in an empty conversation", () => {
  const known = withNewest(null, room(1, 0));
  expect(ids(withNewest(known, room(1, 2)))).toEqual([1, 2]);
});

test("an answer that was overtaken takes nothing away", () => {
  const known = withNewest(null, room(3, 9, [change(4)]));
  const late = withNewest(known, room(1, 6, [change(2)]));
  expect(ids(late)).toEqual([3, 4, 5, 6, 7, 8, 9]);
  expect(late.earlier).toBe(true);
  expect(late.changes).toEqual([change(4)]);
});

test("a change without a post still shows", () => {
  const known = withNewest(null, room(1, 2));
  const next = withNewest(known, room(1, 2, [change(1)]));
  expect(next.changes).toEqual([change(1)]);
});

test("more new posts than one answer holds leave no unseen gap", () => {
  const known = withNewest(null, room(1, 3));
  const next = withNewest(known, room(10, 20));
  expect(ids(next)[0]).toBe(10);
  expect(next.earlier).toBe(true);
});

test("asking twice for earlier posts shows them once", () => {
  const known = withNewest(null, room(5, 6));
  const once = withEarlier(known, room(3, 4));
  expect(ids(withEarlier(once, room(3, 4)))).toEqual([3, 4, 5, 6]);
});

test("the list of threads is the newest one, also without a new post", () => {
  const known = withNewest(null, room(1, 2, [], [thread("a", 1, 5)]));
  const next = [thread("b", 9), thread("a", 1, 5)];
  expect(withNewest(known, room(1, 2, [], next)).threads).toEqual(next);
  // A task that was renamed or moved: nothing newer, but still the newer answer.
  const moved = [{ ...thread("a", 1, 5), column: "Done" }];
  expect(withNewest(known, room(1, 2, [], moved)).threads).toEqual(moved);
  // Overtaken by the one before.
  const late = withNewest(known, room(1, 1, [], [thread("a", 1, 3)]));
  expect(late.threads).toEqual([thread("a", 1, 5)]);
  // Earlier posts come without threads.
  expect(withEarlier(known, room(1, 1)).threads).toEqual(known.threads);
});

const keys = (conversation: Conversation) =>
  logItems(conversation).map((item) => item.key);

test("posts, changes and threads stand in the order they happened", () => {
  const changes = [change(4), change(2)];
  const threads = [thread("late", 5, 9), thread("early", 2, 3)];
  expect(keys(room(1, 5, changes, threads))).toEqual([
    "post-1",
    "post-2",
    "thread-early",
    "change-2",
    "post-3",
    "post-4",
    "change-4",
    "post-5",
    "thread-late",
  ]);
});

test("what is older than the first post waits for the earlier ones", () => {
  const changes = [change(6), change(2)];
  const threads = [thread("new", 7), thread("old", 1)];
  const known = withNewest(null, room(5, 6, changes, threads));
  expect(keys(known)).toEqual(["post-5", "post-6", "change-6", "thread-new"]);
  expect(keys(withEarlier(known, room(1, 4)))).toContain("thread-old");
  // Without any post there is nothing to wait for.
  expect(keys({ ...known, posts: [] })).toContain("thread-old");
});

test("posts stay in their order when the clock was set back", () => {
  const posts = [post(1), post(2), post(3)].map((one, index) => ({
    ...one,
    atMs: [10, 4, 12][index],
  }));
  const conversation = { ...room(1, 0), posts, changes: [change(11)] };
  expect(keys(conversation)).toEqual([
    "post-1",
    "post-2",
    "change-11",
    "post-3",
  ]);
});
