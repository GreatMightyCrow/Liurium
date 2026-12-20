import { type SyntheticEvent, useEffect, useState } from "react";
import {
  type AgentProgram,
  agentProgram,
  type BlockedPaths,
  blockedPaths,
  blockPath,
  chooseAgentProgram,
  forgetAgentProgram,
  getCurrentProject,
  unblockPath,
} from "../lib/ipc/commands";
import type { CommandError } from "../lib/ipc/errors";
import { Button } from "../ui/Button";
import { ErrorState, LoadingState } from "../ui/StateView";
import { TextField } from "../ui/TextField";
import { errorOf } from "./agents/useMeeting";
import { commandErrorMessage } from "./commandErrorMessage";
import { Row, Section } from "./SettingsParts";
import styles from "./SettingsPage.module.css";

interface Project {
  id: string;
  name: string;
  blocked: BlockedPaths;
}

type Loaded =
  | { status: "loading" }
  | { status: "ready"; program: AgentProgram; project: Project | null }
  | { status: "failed"; error: CommandError };

async function load(): Promise<Loaded> {
  try {
    const [program, current] = await Promise.all([
      agentProgram(),
      getCurrentProject(),
    ]);
    if (current.state !== "open") {
      return { status: "ready", program, project: null };
    }
    const { id, name } = current.project;
    const blocked = await blockedPaths(id);
    return { status: "ready", program, project: { id, name, blocked } };
  } catch (reason) {
    return { status: "failed", error: errorOf(reason) };
  }
}

// What agents' sessions start and what they do not get to see (M5-007). Nothing here
// starts a program.
export function AgentSettings() {
  const [loaded, setLoaded] = useState<Loaded>({ status: "loading" });
  useEffect(() => {
    let active = true;
    void load().then((next) => {
      if (active) {
        setLoaded(next);
      }
    });
    return () => {
      active = false;
    };
  }, []);

  if (loaded.status === "loading") {
    return <LoadingState label="Loading agent settings…" />;
  }
  if (loaded.status === "failed") {
    return (
      <ErrorState
        title="Agent settings could not be loaded"
        description={commandErrorMessage(loaded.error)}
      />
    );
  }
  return (
    <Section
      title="Agents"
      intro="For sessions you start in Liurium. Agents you start elsewhere, such as in VS Code, follow their own settings."
    >
      <Program first={loaded.program} />
      {loaded.project === null ? (
        <Row
          label="Kept from sessions"
          hint="Open a project to see and change what its sessions cannot read."
        >
          {null}
        </Row>
      ) : (
        <Blocked project={loaded.project} />
      )}
    </Section>
  );
}

function Program({ first }: { first: AgentProgram }) {
  const [program, setProgram] = useState(first);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const run = (action: () => Promise<AgentProgram | null>) => {
    setBusy(true);
    setProblem(null);
    action()
      .then(
        (next) => {
          if (next !== null) {
            setProgram(next);
          }
        },
        (reason: unknown) => {
          setProblem(
            `The program was not changed. ${commandErrorMessage(errorOf(reason))}`,
          );
        },
      )
      .finally(() => {
        setBusy(false);
      });
  };
  return (
    <>
      <Row
        label="Claude Code"
        hint={
          <>
            {program.chosen
              ? "The program you chose:"
              : "Where its installer puts it:"}{" "}
            <span className={styles.path}>
              {program.path ?? "unknown, choose the program yourself"}
            </span>
          </>
        }
      >
        <div className={styles.restart}>
          {program.chosen && (
            <Button
              variant="ghost"
              disabled={busy}
              onClick={() => {
                run(forgetAgentProgram);
              }}
            >
              Use the usual place
            </Button>
          )}
          <Button
            disabled={busy}
            onClick={() => {
              run(chooseAgentProgram);
            }}
          >
            Choose program…
          </Button>
        </div>
      </Row>
      {problem !== null && (
        <p role="alert" className={styles.problem}>
          {problem}
        </p>
      )}
    </>
  );
}

function Blocked({ project }: { project: Project }) {
  const [blocked, setBlocked] = useState(project.blocked);
  const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const run = (
    action: () => Promise<BlockedPaths>,
    say: (error: CommandError) => string,
    done?: () => void,
  ) => {
    setBusy(true);
    setProblem(null);
    action()
      .then(
        (next) => {
          setBlocked(next);
          done?.();
        },
        (reason: unknown) => {
          setProblem(say(errorOf(reason)));
        },
      )
      .finally(() => {
        setBusy(false);
      });
  };
  const add = (event: SyntheticEvent) => {
    event.preventDefault();
    const wanted = path.trim();
    if (wanted === "" || busy) {
      return;
    }
    run(
      () => blockPath(project.id, wanted),
      (error) =>
        error.kind === "notFound"
          ? "There is no such file or folder in the project."
          : commandErrorMessage(error),
      () => {
        setPath("");
      },
    );
  };

  return (
    <div className={`${styles.row} ${styles.stacked}`}>
      <div className={styles.rowText}>
        <h3 className={styles.rowLabel}>
          Kept from sessions in {project.name}
        </h3>
        <p className={styles.rowHint}>
          Sessions can never read, list or search these names:{" "}
          <span className={styles.path}>{blocked.always.join(", ")}</span>
        </p>
      </div>
      <form className={styles.add} onSubmit={add}>
        <TextField
          label="Keep another file or folder from them"
          description="A path inside the project, such as notes/private. If you rename it later, add it again."
          error={problem ?? undefined}
          value={path}
          onChange={(event) => {
            setPath(event.target.value);
          }}
        />
        <Button type="submit" disabled={busy || path.trim() === ""}>
          Add
        </Button>
      </form>
      {blocked.own.length > 0 && (
        <ul aria-label="Your own entries" className={styles.entries}>
          {blocked.own.map((entry) => (
            <li key={entry} className={styles.entry}>
              <span className={styles.path}>{entry}</span>
              <Button
                variant="ghost"
                size="sm"
                disabled={busy}
                aria-label={`Remove ${entry}`}
                onClick={() => {
                  run(
                    () => unblockPath(project.id, entry),
                    commandErrorMessage,
                  );
                }}
              >
                Remove
              </Button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
