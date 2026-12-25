import { useEffect, useId, useState } from "react";
import {
  agentAvailability,
  type AgentAvailability,
  type SessionLevel,
  startSession,
} from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { Dialog, DialogClose } from "../../ui/Dialog";
import { RadioGroup } from "../../ui/RadioGroup";
import { commandErrorMessage } from "../commandErrorMessage";
import { levelMeanings, levelNames, levels, missing } from "./sessionWords";
import { errorOf } from "./useMeeting";
import styles from "./StartSession.module.css";

/** As much as one message may hold in Rust. */
const MOST_BYTES = 64 * 1024;

interface StartSessionProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  project: string;
  folder: string | null;
  /** Another session may change files, so this one can only read (T21). */
  editing: boolean;
  text: string;
  onText: (text: string) => void;
  onStarted: (session: number) => void;
}

/** Everything that counts before a session starts (M5-007): the whole text, where, what
 *  it may do and what leaves the computer. Claude Code is looked up only while this is
 *  open, and nothing is sent before Start. */
export function StartSession({
  open,
  onOpenChange,
  project,
  folder,
  editing,
  text,
  onText,
  onStarted,
}: StartSessionProps) {
  const fieldId = useId();
  const statusId = useId();
  /** `null` while looking. */
  const [found, setFound] = useState<AgentAvailability | null>(null);
  const [round, setRound] = useState(0);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  // Read only comes first and is where every new session starts.
  const [chosen, setChosen] = useState<SessionLevel>("readOnly");
  const level = editing ? "readOnly" : chosen;

  useEffect(() => {
    if (!open) {
      return;
    }
    let current = true;
    agentAvailability().then(
      (agents) => {
        if (current) {
          // Claude Code is the only one so far (M5-013).
          setFound(
            agents.length === 0 ? "checkFailed" : agents[0].availability,
          );
        }
      },
      (reason: unknown) => {
        if (current) {
          setFound("checkFailed");
          setProblem(commandErrorMessage(errorOf(reason)));
        }
      },
    );
    return () => {
      current = false;
    };
  }, [open, round]);

  const change = (next: boolean) => {
    if (!next) {
      setFound(null);
      setProblem(null);
      setChosen("readOnly");
    }
    onOpenChange(next);
  };
  const tooLong = new TextEncoder().encode(text).length > MOST_BYTES;
  const ready = found === "ready" && text.trim() !== "" && !tooLong && !busy;

  const start = () => {
    setBusy(true);
    setProblem(null);
    startSession(project, text, level)
      .then(
        (started) => {
          if (started.state === "unavailable") {
            setFound(started.availability);
            return;
          }
          change(false);
          onStarted(started.id);
        },
        (reason: unknown) => {
          setProblem(
            `No session was started. ${commandErrorMessage(errorOf(reason))}`,
          );
        },
      )
      .finally(() => {
        setBusy(false);
      });
  };

  const lacks = found === null ? null : missing[found];
  return (
    <Dialog
      open={open}
      onOpenChange={change}
      wide
      title="New Claude Code session"
      actions={
        <>
          <DialogClose>Cancel</DialogClose>
          <Button variant="primary" disabled={!ready} onClick={start}>
            {busy ? "Starting…" : "Start session"}
          </Button>
        </>
      }
    >
      <div className={styles.field}>
        <label htmlFor={fieldId} className={styles.label}>
          What should Claude Code do?
        </label>
        <textarea
          id={fieldId}
          className={styles.text}
          aria-describedby={statusId}
          value={text}
          readOnly={busy}
          onChange={(event) => {
            onText(event.target.value);
          }}
        />
      </div>
      <div className={styles.levels}>
        <RadioGroup
          label="What may Claude Code do?"
          value={level}
          disabled={busy}
          options={levels.map((one) => ({
            value: one,
            label: levelNames[one],
            description: levelMeanings[one],
            disabled: editing && one !== "readOnly",
          }))}
          onChange={setChosen}
        />
        {editing && (
          <p className={styles.reason}>
            Another session can change files. Only one session at a time may, so
            this one reads only.
          </p>
        )}
      </div>
      <dl className={styles.facts}>
        <dt>Project</dt>
        <dd>
          <bdi>{folder ?? "The open project"}</bdi>
        </dd>
        <dt>Sent to Anthropic</dt>
        <dd>
          This text and what Claude Code reads in the project. It uses your own
          Claude account.
        </dd>
        <dt>Kept back</dt>
        <dd>
          .env files, keys, .git, .liurium and what you added in Settings under
          Agents. No commands at any level.
        </dd>
      </dl>
      <div id={statusId} className={styles.status}>
        <p role="status">
          {found === null && "Looking for Claude Code…"}
          {lacks}
        </p>
        {lacks !== null && (
          <Button
            size="sm"
            onClick={() => {
              setFound(null);
              setProblem(null);
              setRound(round + 1);
            }}
          >
            Check again
          </Button>
        )}
        {tooLong && (
          <p role="alert" className={styles.problem}>
            This text is too long. A message can have at most 64 KB.
          </p>
        )}
        {problem !== null && (
          <p role="alert" className={styles.problem}>
            {problem}
          </p>
        )}
      </div>
    </Dialog>
  );
}
