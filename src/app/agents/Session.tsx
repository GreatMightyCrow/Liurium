import { ArrowLeft, ChevronDown, Eye, Folder, Pencil } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import {
  lowerSession,
  sayToSession,
  type SessionInfo,
  type SessionLevel,
  stopSession,
} from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { Menu, MenuItem } from "../../ui/Menu";
import { ErrorState, LoadingState } from "../../ui/StateView";
import { commandErrorMessage } from "../commandErrorMessage";
import { Composer } from "./Composer";
import { SessionLog } from "./SessionLog";
import { levelNames, levels, phaseNames, runningTime } from "./sessionWords";
import { errorOf } from "./useMeeting";
import type { OpenSession } from "./useSessions";
import styles from "./Session.module.css";

interface SessionProps {
  id: number;
  /** What the list says about it; missing until the list has it. */
  info: SessionInfo | undefined;
  /** What it said and did, read by the page around it. */
  open: OpenSession;
  folder: string | null;
  backLabel: string;
  onBack: () => void;
}

/** A session in the place of the chat (M5-007). Folder, what it may do, its state, its
 *  time and Stop are always in sight. Use a `key` when the session changes. */
export function Session({
  id,
  info: listed,
  open,
  folder,
  backLabel,
  onBack,
}: SessionProps) {
  const titleId = useId();
  const back = useRef<HTMLButtonElement>(null);
  const { talk, error, reload } = open;
  const [stopping, setStopping] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  // The later of the two: both only ever go on.
  const info = talk?.info.endedMs != null ? talk.info : (listed ?? talk?.info);
  // Rust wakes the page at least every 30 seconds, so the time goes on.
  const now = new Date();
  const ended = info !== undefined && info.endedMs !== null;

  // What was clicked to come here may be gone.
  useEffect(() => {
    back.current?.focus();
  }, []);
  // Stop and the field go when the session ends; the focus would go with them.
  useEffect(() => {
    if (ended && document.activeElement === document.body) {
      back.current?.focus();
    }
  }, [ended]);

  const stop = () => {
    setStopping(true);
    setProblem(null);
    stopSession(id).catch((reason: unknown) => {
      setStopping(false);
      setProblem(
        `The session was not stopped. ${commandErrorMessage(errorOf(reason))}`,
      );
    });
  };

  return (
    <section aria-labelledby={titleId} className={styles.session}>
      <header className={styles.head}>
        <Button
          ref={back}
          variant="ghost"
          size="sm"
          className={styles.back}
          onClick={onBack}
        >
          <ArrowLeft className={styles.icon} strokeWidth={1.5} aria-hidden />
          {backLabel}
        </Button>
        <div className={styles.about}>
          <h2 id={titleId} className={styles.title}>
            <bdi>{info?.title ?? "Session"}</bdi>
          </h2>
          {!ended && (
            <Button
              variant="danger"
              size="sm"
              className={styles.stop}
              disabled={stopping || info?.phase === "stopping"}
              onClick={stop}
            >
              Stop
            </Button>
          )}
        </div>
        <div className={styles.facts}>
          {info !== undefined && (
            <>
              <span className={styles.phase}>{phaseNames[info.phase]}</span>
              <span>{runningTime(info, now)}</span>
            </>
          )}
          {info !== undefined && (
            <Level
              level={info.level}
              ended={ended}
              onLower={(level) => {
                setProblem(null);
                lowerSession(id, level).catch((reason: unknown) => {
                  setProblem(
                    `The level was not changed. ${commandErrorMessage(errorOf(reason))}`,
                  );
                });
              }}
            />
          )}
          {folder !== null && (
            <span className={styles.fact}>
              <Folder className={styles.icon} strokeWidth={1.5} aria-hidden />
              <bdi>{folder}</bdi>
            </span>
          )}
        </div>
      </header>
      {problem !== null && (
        <p role="alert" className={styles.problem}>
          {problem}
        </p>
      )}
      {talk === null ? (
        <div className={styles.state}>
          {error === null ? (
            <LoadingState label="Loading session…" />
          ) : (
            <ErrorState
              title="The session could not be loaded"
              description={commandErrorMessage(error)}
              action={<Button onClick={reload}>Try again</Button>}
            />
          )}
        </div>
      ) : (
        <>
          {error !== null && (
            <p role="alert" className={styles.problem}>
              What is new could not be loaded.{" "}
              <Button size="sm" onClick={reload}>
                Try again
              </Button>
            </p>
          )}
          <SessionLog
            session={id}
            talk={talk}
            phase={info?.phase ?? talk.info.phase}
            onAnswered={reload}
          />
          {!ended && (
            <Composer
              place={`session/${String(id)}`}
              label={
                info?.phase === "waiting"
                  ? "Claude Code waits for your answer above"
                  : "Write to Claude Code"
              }
              gone="That session no longer exists."
              waiting={info?.phase !== "yourTurn"}
              send={async (text) => {
                try {
                  await sayToSession(id, text);
                  return null;
                } catch (reason) {
                  return errorOf(reason);
                }
              }}
            />
          )}
        </>
      )}
    </section>
  );
}

/** What the session may do. A running one can only go down; a session that ended, or
 *  reads only, has nothing to choose. */
function Level({
  level,
  ended,
  onLower,
}: {
  level: SessionLevel;
  ended: boolean;
  onLower: (level: SessionLevel) => void;
}) {
  const Icon = level === "readOnly" ? Eye : Pencil;
  const lower = levels.slice(0, levels.indexOf(level));
  const name = (
    <>
      <Icon className={styles.icon} strokeWidth={1.5} aria-hidden />
      {levelNames[level]}
    </>
  );
  if (ended || lower.length === 0) {
    return <span className={styles.fact}>{name}</span>;
  }
  return (
    <Menu
      trigger={
        <Button
          variant="ghost"
          size="sm"
          className={styles.level}
          aria-label={`${levelNames[level]}. Lower what this session may do`}
        >
          {name}
          <ChevronDown className={styles.icon} strokeWidth={1.5} aria-hidden />
        </Button>
      }
    >
      {lower.map((one) => (
        <MenuItem
          key={one}
          onSelect={() => {
            onLower(one);
          }}
        >
          Lower to {levelNames[one]}
        </MenuItem>
      ))}
    </Menu>
  );
}
