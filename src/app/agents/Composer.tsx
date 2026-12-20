import { useId, useState } from "react";
import type { CommandError } from "../../lib/ipc/errors";
import { Button } from "../../ui/Button";
import { commandErrorMessage } from "../commandErrorMessage";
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
  send: (text: string) => Promise<CommandError | null>;
}

/** Writes to the agents. Enter sends, Shift + Enter starts a new line. */
export function Composer({
  place,
  label,
  gone = "That task no longer exists.",
  waiting = false,
  send,
}: ComposerProps) {
  const [text, setText] = useState(unsent.get(place) ?? "");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<CommandError | null>(null);
  const errorId = useId();
  const empty = text.trim() === "";

  const type = (next: string) => {
    setText(next);
    if (next === "") {
      unsent.delete(place);
    } else {
      unsent.set(place, next);
    }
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
      <div className={styles.field}>
        <textarea
          className={styles.text}
          aria-label={label}
          aria-describedby={error === null ? undefined : errorId}
          placeholder={label}
          rows={1}
          value={text}
          // Not `disabled`, which would take the focus away.
          readOnly={busy}
          onChange={(event) => {
            type(event.target.value);
          }}
          onKeyDown={(event) => {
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
