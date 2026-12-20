import { Ban, ChevronRight, FileText, Folder, Search } from "lucide-react";
import { useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { SessionLook, SessionPhase } from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import {
  endings,
  type Looked,
  lookTarget,
  lookWords,
  type SessionItem,
  sessionItems,
} from "./sessionWords";
import type { SessionTalk } from "./useSessions";
import styles from "./Session.module.css";

/** Within this many pixels of the end, what is new is followed. */
const NEAR_END = 32;

/** What was said and looked at in a session, as a page to read: the user's words as
 *  blocks, the answers in full width. All of it is plain text. */
export function SessionLog({
  talk,
  phase,
}: {
  talk: SessionTalk;
  phase: SessionPhase;
}) {
  const log = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);
  const known = useRef<number | null>(null);
  const [unseen, setUnseen] = useState(false);
  const items = useMemo(
    () => sessionItems(talk.entries, talk.first),
    [talk.entries, talk.first],
  );
  const count = talk.first + talk.entries.length;
  const newest = talk.entries[talk.entries.length - 1];
  const mine = talk.entries.length > 0 && newest.what === "you";

  // Follows what is new. An answer comes whole, so a long one is shown from its
  // beginning and not from its end.
  useLayoutEffect(() => {
    const element = log.current;
    const before = known.current;
    known.current = count;
    if (element === null || before === count) {
      return;
    }
    if (before !== null && !atEnd.current && !mine) {
      setUnseen(true);
      return;
    }
    element.scrollTop = element.scrollHeight;
    const first = Array.from(
      element.querySelectorAll<HTMLElement>("[data-entry]"),
    ).find((one) => Number(one.dataset.entry) >= (before ?? count));
    if (first !== undefined && first.offsetTop < element.scrollTop) {
      element.scrollTop = first.offsetTop;
    }
  }, [count, mine]);

  return (
    <div className={styles.logArea}>
      {/* Scrolls, so it takes the focus for the arrow keys. */}
      <div
        ref={log}
        role="log"
        aria-label="Session"
        tabIndex={0}
        className={styles.log}
        onScroll={({ currentTarget }) => {
          const { scrollHeight, scrollTop, clientHeight } = currentTarget;
          atEnd.current = scrollHeight - scrollTop - clientHeight < NEAR_END;
          if (atEnd.current) {
            setUnseen(false);
          }
        }}
      >
        {talk.cut && (
          <p className={styles.hint}>
            The beginning of this session is no longer kept.
          </p>
        )}
        {items.map((item) => (
          <Item key={item.key} item={item} />
        ))}
        <p role="status" className={styles.hint}>
          {phase === "starting" && "Claude Code is starting…"}
          {phase === "running" && "Claude Code is answering…"}
          {endings[phase]}
        </p>
      </div>
      {unseen && (
        <Button
          size="sm"
          className={styles.unseen}
          onClick={() => {
            if (log.current !== null) {
              log.current.scrollTop = log.current.scrollHeight;
            }
            setUnseen(false);
          }}
        >
          New answer
        </Button>
      )}
    </div>
  );
}

function Item({ item }: { item: SessionItem }) {
  if (item.kind === "looks") {
    return <Looks looks={item.looks} number={item.key} />;
  }
  const { entry, key } = item;
  switch (entry.what) {
    case "you":
      return (
        <article aria-label="You" data-entry={key} className={styles.you}>
          <p className={styles.text}>{entry.text}</p>
        </article>
      );
    case "agent":
      return (
        <article
          aria-label="Claude Code"
          data-entry={key}
          className={styles.agent}
        >
          <p className={styles.text}>{entry.text}</p>
          {entry.cut && (
            <p className={styles.hint}>
              This answer was longer. Liurium keeps at most 64 KB of it.
            </p>
          )}
        </article>
      );
    case "stepLimit":
      return (
        <p data-entry={key} className={styles.notice}>
          The answer stopped after 100 steps. Write to go on.
        </p>
      );
    case "answerFailed":
      return (
        <p data-entry={key} className={styles.notice}>
          Claude Code could not finish this answer. You can write again.
        </p>
      );
  }
}

const icons: Record<SessionLook, typeof FileText> = {
  read: FileText,
  list: Folder,
  search: Search,
};

/** Folded, as an answer often needs many files; what was refused is always in sight. */
function Looks({ looks, number }: { looks: Looked[]; number: number }) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  const refused = looks.filter(({ outcome }) => outcome === "refused");
  const others = looks.filter(({ outcome }) => outcome !== "refused");
  return (
    <div data-entry={number} className={styles.looks}>
      {others.length > 0 && (
        <>
          <button
            type="button"
            className={styles.fold}
            aria-expanded={open}
            aria-controls={open ? listId : undefined}
            onClick={() => {
              setOpen(!open);
            }}
          >
            <ChevronRight
              className={styles.icon}
              strokeWidth={1.5}
              aria-hidden
            />
            Looked at{" "}
            {others.length === 1
              ? "1 place"
              : `${String(others.length)} places`}
          </button>
          {open && <LookList id={listId} looks={others} />}
        </>
      )}
      {refused.length > 0 && <LookList looks={refused} />}
    </div>
  );
}

function LookList({ id, looks }: { id?: string; looks: Looked[] }) {
  return (
    <ul id={id} className={styles.lookList}>
      {looks.map((one, index) => {
        const refused = one.outcome === "refused";
        const Icon = refused ? Ban : icons[one.look];
        return (
          // Entries are only ever added at the end.
          <li
            key={index}
            className={styles.look}
            data-refused={refused ? "" : undefined}
          >
            <Icon className={styles.icon} strokeWidth={1.5} aria-hidden />
            <span className={styles.verb}>{lookWords(one)}</span>{" "}
            <bdi className={styles.target}>{lookTarget(one)}</bdi>
          </li>
        );
      })}
    </ul>
  );
}
