import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { AgentChange, Post, Thread } from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { AgentTile } from "./AgentTile";
import { type Conversation, type LogItem, logItems } from "./conversation";
import { RestoreNote } from "./RestoreNote";
import {
  changeWords,
  clock,
  fullTime,
  kindNames,
  taskState,
  threadSize,
  writerName,
} from "./words";
import styles from "./Conversation.module.css";

/** Within this many pixels of the end, new posts are followed. */
const NEAR_END = 32;

/** Where the reader is in a log. */
interface Place {
  top: number;
  /** Measured from the end, so earlier posts push nothing away. */
  fromEnd: number;
  atEnd: boolean;
  first: string;
  last: string;
  /** The last item when the reader scrolled up; `null` at the end. */
  leftAt: string | null;
}

/** Keeps the reader's place. One made outside the log survives a look into a thread. */
export interface Bookmark {
  read: () => Place;
  keep: (change: Partial<Place>) => void;
}

export function newBookmark(): Bookmark {
  let place: Place = {
    top: 0,
    fromEnd: 0,
    atEnd: true,
    first: "",
    last: "",
    leftAt: null,
  };
  return {
    read: () => place,
    keep: (change) => {
      place = { ...place, ...change };
    },
  };
}

interface LogProps {
  project: string;
  label: string;
  conversation: Conversation;
  showEarlier: () => Promise<void>;
  bookmark?: Bookmark;
  /** In the chat: opens a task's thread. */
  onOpenThread?: (thread: Thread) => void;
  /** In the chat: the thread the reader comes back from, which gets the focus. */
  cameFrom?: string | null;
}

/** What was written and done, newest at the bottom. New posts come into view by
 *  themselves unless the reader has scrolled up. */
export function Log({
  project,
  label,
  conversation,
  showEarlier,
  bookmark,
  onOpenThread,
  cameFrom = null,
}: LogProps) {
  const log = useRef<HTMLDivElement>(null);
  const [own] = useState(newBookmark);
  const { read, keep } = bookmark ?? own;
  const [leftAt, setLeftAt] = useState(() => read().leftAt);
  const [busy, setBusy] = useState(false);
  const items = useMemo(() => logItems(conversation), [conversation]);
  const now = new Date();

  const toEnd = useCallback(() => {
    const element = log.current;
    if (element !== null) {
      element.scrollTop = element.scrollHeight;
      keep({ top: element.scrollTop });
    }
    keep({ atEnd: true });
  }, [keep]);

  const leave = (at: string | null) => {
    keep({ leftAt: at });
    setLeftAt(at);
  };

  // First back to where the reader was, then whatever came since.
  useLayoutEffect(() => {
    const element = log.current;
    if (element === null) {
      return;
    }
    const { atEnd, top } = read();
    element.scrollTop = atEnd ? element.scrollHeight : top;
    if (cameFrom !== null) {
      const thread = Array.from(
        element.querySelectorAll<HTMLElement>("[data-thread]"),
      ).find((one) => one.dataset.thread === cameFrom);
      (thread ?? element).focus({ preventScroll: true });
    }
  }, [read, cameFrom]);

  const first = items.length === 0 ? "" : items[0].key;
  const newest = items.length === 0 ? null : items[items.length - 1];
  const last = newest?.key ?? "";
  const mine = newest?.kind === "post" && newest.post.author === "you";
  useLayoutEffect(() => {
    const before = read();
    const come = last !== before.last;
    const more = first !== before.first;
    keep({ first, last });
    const element = log.current;
    if (element === null) {
      return;
    }
    if (come) {
      if (before.atEnd || mine) {
        toEnd();
      }
    } else if (more) {
      element.scrollTop = element.scrollHeight - before.fromEnd;
      keep({ top: element.scrollTop });
    }
  }, [first, last, mine, read, keep, toEnd]);

  return (
    <div className={styles.logArea}>
      {/* Scrolls, so it takes the focus for the arrow keys. */}
      <div
        ref={log}
        role="log"
        aria-label={label}
        aria-busy={busy}
        tabIndex={0}
        className={styles.log}
        onScroll={(event) => {
          const { scrollHeight, scrollTop, clientHeight } = event.currentTarget;
          const fromEnd = scrollHeight - scrollTop;
          const atEnd = fromEnd - clientHeight < NEAR_END;
          keep({ top: scrollTop, fromEnd, atEnd });
          leave(atEnd ? null : (leftAt ?? last));
        }}
      >
        {conversation.earlier && (
          <Button
            variant="ghost"
            size="sm"
            className={styles.earlier}
            disabled={busy}
            onClick={() => {
              const element = log.current;
              if (element !== null) {
                keep({ fromEnd: element.scrollHeight - element.scrollTop });
              }
              setBusy(true);
              void showEarlier().finally(() => {
                setBusy(false);
              });
            }}
          >
            Show earlier posts
          </Button>
        )}
        {items.map((item) => (
          <Item
            key={item.key}
            project={project}
            item={item}
            now={now}
            onOpenThread={onOpenThread}
          />
        ))}
      </div>
      {leftAt !== null && leftAt !== last && !mine && (
        <Button
          size="sm"
          className={styles.unseen}
          onClick={() => {
            toEnd();
            leave(null);
          }}
        >
          New posts
        </Button>
      )}
    </div>
  );
}

function Item({
  project,
  item,
  now,
  onOpenThread,
}: {
  project: string;
  item: LogItem;
  now: Date;
  onOpenThread?: (thread: Thread) => void;
}) {
  switch (item.kind) {
    case "post":
      return <PostItem post={item.post} now={now} />;
    case "change":
      return (
        <ChangeLine
          project={project}
          change={item.change}
          now={now}
          inThread={onOpenThread === undefined}
        />
      );
    case "thread":
      return (
        <ThreadCard
          thread={item.thread}
          now={now}
          onOpen={() => onOpenThread?.(item.thread)}
        />
      );
  }
}

function When({ atMs, now }: { atMs: number; now: Date }) {
  return (
    <time
      className={styles.time}
      dateTime={new Date(atMs).toISOString()}
      title={fullTime(atMs)}
    >
      {clock(atMs, now)}
    </time>
  );
}

function PostItem({ post, now }: { post: Post; now: Date }) {
  const kind = kindNames[post.kind];
  const own = post.author === "you";
  const name = writerName(post);
  return (
    // The user's own posts stand at the other side instead of under a name.
    <article
      className={styles.post}
      data-author={post.author}
      aria-label={own ? name : undefined}
    >
      {!own && <AgentTile name={post.author === "agent" ? name : ""} />}
      <div className={styles.said}>
        <header className={styles.postHead}>
          {!own && <span className={styles.writer}>{name}</span>}
          <When atMs={post.atMs} now={now} />
        </header>
        <div className={styles.bubble}>
          {kind !== null && <span className={styles.kind}>{kind}</span>}
          <p className={styles.postText}>{post.text}</p>
        </div>
      </div>
    </article>
  );
}

function ChangeLine({
  project,
  change,
  now,
  inThread,
}: {
  project: string;
  change: AgentChange;
  now: Date;
  inThread: boolean;
}) {
  return (
    <p className={styles.change}>
      {/* Set apart, so no name can turn the words around it. */}
      <bdi>{change.agent}</bdi>
      {changeWords(change, inThread).map((part, index) => (
        // The parts of one line never change places.
        <span key={index}>
          {" "}
          {typeof part === "string" ? (
            part
          ) : (
            <bdi className={styles.name}>{part.name}</bdi>
          )}
        </span>
      ))}{" "}
      <When atMs={change.atMs} now={now} />
      {change.canRestore && (
        <>
          {" "}
          <RestoreNote project={project} change={change} />
        </>
      )}
    </p>
  );
}

function ThreadCard({
  thread,
  now,
  onOpen,
}: {
  thread: Thread;
  now: Date;
  onOpen: () => void;
}) {
  const { task, agents } = thread;
  return (
    <button
      type="button"
      className={styles.thread}
      data-thread={task.id}
      onClick={onOpen}
    >
      <span className={styles.threadHead}>
        <bdi className={styles.writer}>{task.title}</bdi>{" "}
        <span className={styles.state}>{taskState(thread)}</span>
      </span>{" "}
      <span className={styles.threadFoot}>
        {agents.length > 0 && (
          <span
            role="img"
            aria-label={agents.join(", ")}
            className={styles.tiles}
          >
            {agents.map((name) => (
              <AgentTile key={name} name={name} size="sm" />
            ))}
          </span>
        )}{" "}
        <span>
          {threadSize(thread)}, last active {clock(thread.lastMs, now)}
        </span>
      </span>
    </button>
  );
}
