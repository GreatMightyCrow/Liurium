import { useId, useRef, useState } from "react";
import type { CommandError } from "../../lib/ipc/errors";
import { Button } from "../../ui/Button";
import { commandErrorMessage } from "../commandErrorMessage";
import { mention, suggestions, type Typing, typingAt } from "./mentions";
import styles from "./Conversation.module.css";

// What was typed but not sent survives leaving the page, until Liurium closes. The chat
// and every thread have their own.
const unsent = new Map<string, string>();

interface ComposerProps {
  /** Where this writes, so what was not sent is kept for each place. */
  place: string;
  label: string;
  /** Said when the place is gone. */
  gone?: string;
  /** Nothing can be sent now; writing can go on. */
  waiting?: boolean;
  /** The agents here, suggested after an `@` (M5-020). */
  names?: readonly string[];
  send: (text: string) => Promise<CommandError | null>;
}

/** Writes to the agents. Enter sends, Shift + Enter starts a new line. After an `@` it
 *  suggests the agents' names: arrow keys choose, Enter or Tab takes one, Escape closes. */
export function Composer({
  place,
  label,
  gone = "That task no longer exists.",
  waiting = false,
  names = [],
  send,
}: ComposerProps) {
  const [text, setText] = useState(unsent.get(place) ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const [caret, setCaret] = useState<number | null>(null);
  /** The `@` whose list was closed with Escape. */
  const [closedAt, setClosedAt] = useState<number | null>(null);
  const [chosen, setChosen] = useState(0);
  const field = useRef<HTMLTextAreaElement>(null);
  const errorId = useId();
  const listId = useId();
  const empty = text.trim() === "";

  const typing: Typing | null = caret === null ? null : typingAt(text, caret);
  const offered =
    typing === null || typing.start === closedAt
      ? []
      : suggestions(names, typing.typed);
  const choosing = offered.length > 0;
  const current = Math.min(chosen, offered.length - 1);

  const type = (next: string) => {
    setText(next);
    if (next === "") {
      unsent.delete(place);
    } else {
      unsent.set(place, next);
    }
  };

  const follow = (element: HTMLTextAreaElement) => {
    setCaret(element.selectionStart);
  };

  const take = (name: string) => {
    if (typing === null || caret === null) {
      return;
    }
    const next = mention(text, caret, typing, name);
    type(next.text);
    setCaret(next.caret);
    setChosen(0);
    // After React has put the new text in.
    requestAnimationFrame(() => {
      field.current?.setSelectionRange(next.caret, next.caret);
    });
  };

  const submit = () => {
    if (empty || busy || waiting) {
      return;
    }
    setBusy(true);
    void send(text).then((problem) => {
      setBusy(false);
      setError(problem);
      if (problem === null) {
        type("");
      }
    });
  };

  return (
    <form
      className={styles.composer}
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      {error !== null && (
        <p id={errorId} role="alert" className={styles.problem}>
          Not sent.{" "}
          {error.kind === "notFound" ? gone : commandErrorMessage(error)}
        </p>
      )}
      {choosing && (
        <ul
          id={listId}
          role="listbox"
          aria-label="Agents to mention"
          className={styles.mentions}
        >
          {offered.map((name, index) => (
            <li
              key={name}
              id={`${listId}-${String(index)}`}
              role="option"
              aria-selected={index === current}
              className={styles.mention}
              // Keeps the focus in the text.
              onMouseDown={(event) => {
                event.preventDefault();
              }}
              onClick={() => {
                take(name);
              }}
            >
              <bdi>{name}</bdi>
            </li>
          ))}
        </ul>
      )}
      <div className={styles.field}>
        <textarea
          ref={field}
          className={styles.text}
          aria-label={label}
          aria-describedby={error === null ? undefined : errorId}
          aria-autocomplete="list"
          aria-controls={choosing ? listId : undefined}
          aria-activedescendant={
            choosing ? `${listId}-${String(current)}` : undefined
          }
          placeholder={label}
          rows={1}
          value={text}
          // Not `disabled`, which would take the focus away.
          readOnly={busy}
          onChange={(event) => {
            type(event.target.value);
            follow(event.target);
            setChosen(0);
          }}
          onSelect={(event) => {
            follow(event.currentTarget);
          }}
          onBlur={() => {
            setCaret(null);
          }}
          onKeyDown={(event) => {
            if (choosing) {
              if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                event.preventDefault();
                const step = event.key === "ArrowDown" ? 1 : -1;
                setChosen((current + step + offered.length) % offered.length);
                return;
              }
              if (
                (event.key === "Enter" || event.key === "Tab") &&
                !event.shiftKey &&
                !event.nativeEvent.isComposing
              ) {
                event.preventDefault();
                take(offered[current] ?? "");
                return;
              }
              if (event.key === "Escape") {
                event.preventDefault();
                setClosedAt(typing?.start ?? null);
                return;
              }
            }
            if (
              event.key === "Enter" &&
              !event.shiftKey &&
              !event.nativeEvent.isComposing
            ) {
              event.preventDefault();
              submit();
            }
          }}
        />
        <Button
          type="submit"
          variant="primary"
          size="sm"
          disabled={empty || busy || waiting}
        >
          Send
        </Button>
      </div>
    </form>
  );
}
