import { TriangleAlert } from "lucide-react";
import { Fragment, useEffect, useId, useRef, useState } from "react";
import {
  answerSession,
  type SessionAnswer,
  type SessionHunk,
  type SessionQuestion,
} from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { commandErrorMessage } from "../commandErrorMessage";
import { type DiffCell, changeSize, diffRows, sizeWords } from "./diffRows";
import { errorOf } from "./useMeeting";
import { Visible } from "./Visible";
import styles from "./Question.module.css";

/** Before this, only "No" counts: an Enter or click meant for something else must not
 *  allow (T19). */
export const READY_AFTER_MS = 1000;

interface QuestionProps {
  session: number;
  question: SessionQuestion;
  /** The question was answered; the session's view should be read again. */
  onAnswered: () => void;
}

/** A session asks to change a file (M5-019, look C): the whole change, the old text
 *  beside the new. "No" has the focus, so Enter alone says no. */
export function Question({ session, question, onAnswered }: QuestionProps) {
  const titleId = useId();
  const no = useRef<HTMLButtonElement>(null);
  const [ready, setReady] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const { target, created, sensitive, restorable, hunks } = question;
  const forFile = !sensitive && restorable;

  useEffect(() => {
    no.current?.focus();
    const timer = window.setTimeout(() => {
      setReady(true);
    }, READY_AFTER_MS);
    return () => {
      window.clearTimeout(timer);
    };
  }, []);

  const answer = (choice: SessionAnswer) => {
    if (busy || (choice !== "no" && !ready)) {
      return;
    }
    setBusy(true);
    setProblem(null);
    answerSession(session, question.id, choice).then(
      () => {
        onAnswered();
      },
      (reason: unknown) => {
        setBusy(false);
        setProblem(
          `The answer was not taken. ${commandErrorMessage(errorOf(reason))}`,
        );
        onAnswered();
      },
    );
  };

  return (
    <section
      aria-labelledby={titleId}
      className={styles.question}
      data-sensitive={sensitive ? "" : undefined}
    >
      <div className={styles.head}>
        <h3 id={titleId} className={styles.title}>
          {created ? "Create" : "Change"}{" "}
          <bdi className={styles.path}>
            <Visible text={target} path />
          </bdi>
          ?
        </h3>
        <span className={styles.size}>
          {sizeWords(changeSize(hunks), created)}
        </span>
      </div>
      {sensitive && (
        <p className={styles.warning}>
          <TriangleAlert
            className={styles.warningIcon}
            strokeWidth={1.5}
            aria-hidden
          />
          <span>
            This file runs or configures programs by itself. Liurium asks for
            every change to it, also at Edit freely.
          </span>
        </p>
      )}
      {!restorable && (
        <p className={styles.warning}>
          <TriangleAlert
            className={styles.warningIcon}
            strokeWidth={1.5}
            aria-hidden
          />
          <span>
            Liurium could not keep a copy of this file, so this change cannot be
            restored.
          </span>
        </p>
      )}
      <Change hunks={hunks} created={created} />
      {restorable && (
        <p className={styles.note}>
          {created
            ? "Restore later puts the new file in the project’s trash."
            : "Liurium keeps what the file says now. You can restore it from the list of changed files."}
        </p>
      )}
      {problem !== null && (
        <p role="alert" className={styles.problem}>
          {problem}
        </p>
      )}
      <div className={styles.actions}>
        <Button
          ref={no}
          className={styles.no}
          disabled={busy}
          focusableWhenDisabled
          onClick={() => {
            answer("no");
          }}
        >
          No
        </Button>
        <Button
          disabled={busy || !ready}
          focusableWhenDisabled
          onClick={() => {
            answer("yes");
          }}
        >
          Allow
        </Button>
        {forFile && (
          <Button
            disabled={busy || !ready}
            focusableWhenDisabled
            onClick={() => {
              answer("yesForFile");
            }}
          >
            Allow this file for this session
          </Button>
        )}
        <span className={styles.hint}>Enter alone says no.</span>
      </div>
    </section>
  );
}

/** Old and new side by side; a new file has only its new side. Long lines wrap, so no
 *  part of a line is ever out of sight. */
function Change({
  hunks,
  created,
}: {
  hunks: readonly SessionHunk[];
  created: boolean;
}) {
  return (
    <div
      className={styles.change}
      // Scrolls, so it takes the focus for the arrow keys.
      tabIndex={0}
      role="group"
      aria-label={
        created
          ? "The new file"
          : "The change, the text now on the left and after it on the right"
      }
    >
      <table className={styles.table} data-created={created ? "" : undefined}>
        <tbody>
          {hunks.map((hunk, index) => (
            // A question's hunks never change; it is answered or gone.
            <Fragment key={index}>
              {index > 0 && (
                <tr className={styles.between}>
                  <td colSpan={created ? 2 : 4}>
                    <span aria-hidden>⋯</span>
                    <span className={styles.hidden}>
                      Lines in between stay as they are.
                    </span>
                  </td>
                </tr>
              )}
              {diffRows(hunk).map((row, line) => (
                <tr key={line}>
                  {!created && <Cells cell={row.old} />}
                  <Cells cell={row.new} />
                </tr>
              ))}
            </Fragment>
          ))}
        </tbody>
      </table>
    </div>
  );
}

const kindWords: Record<DiffCell["kind"], string | null> = {
  same: null,
  removed: "Removed: ",
  added: "Added: ",
};

function Cells({ cell }: { cell: DiffCell | null }) {
  if (cell === null) {
    return (
      <>
        <td className={styles.number} data-kind="empty" />
        <td className={styles.text} data-kind="empty" />
      </>
    );
  }
  const said = kindWords[cell.kind];
  return (
    <>
      <td className={styles.number} data-kind={cell.kind}>
        {cell.number}
      </td>
      <td className={styles.text} data-kind={cell.kind}>
        {said !== null && <span className={styles.hidden}>{said}</span>}
        <Visible text={cell.text} />
      </td>
    </>
  );
}
