import { MessagesSquare } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useLocation } from "wouter";
import {
  allowAgents,
  type MeetingAgent,
  type MeetingView,
  meetingView,
  waitMeeting,
} from "../lib/ipc/commands";
import { type CommandError, CommandFailure } from "../lib/ipc/errors";
import { Button } from "../ui/Button";
import { PageHeader } from "../ui/PageHeader";
import { EmptyState, ErrorState, LoadingState } from "../ui/StateView";
import { Switch } from "../ui/Switch";
import styles from "./AgentsPage.module.css";
import { ago } from "./ago";
import { connectSteps } from "./agents/connect";
import { commandErrorMessage } from "./commandErrorMessage";

/** After a failed call, for example while the app data folder is unusable. */
const RETRY_AFTER_MS = 5000;

type Loaded =
  | { status: "loading" }
  | { status: "failed"; error: CommandError }
  | { status: "ready"; view: MeetingView };

function errorOf(reason: unknown): CommandError {
  return reason instanceof CommandFailure ? reason.error : { kind: "internal" };
}

// Agents outside Liurium, such as Claude Code or Codex in VS Code (M5-012): the
// project's switch, who is connected now, and how to connect one.
export function AgentsPage() {
  const { loaded, reload } = useMeeting();
  return (
    <>
      <PageHeader title="Agents" />
      <Content loaded={loaded} onReload={reload} />
    </>
  );
}

/** The view, kept current: Rust answers the waiting call when something changed. */
function useMeeting(): { loaded: Loaded; reload: () => Promise<void> } {
  const [loaded, setLoaded] = useState<Loaded>({ status: "loading" });
  /** Only the newest answer counts; an older one may arrive after it. */
  const asked = useRef(0);

  const load = useCallback(async (): Promise<MeetingView | null> => {
    asked.current += 1;
    const mine = asked.current;
    try {
      const view = await meetingView();
      if (mine === asked.current) {
        setLoaded({ status: "ready", view });
      }
      return view;
    } catch (reason) {
      if (mine === asked.current) {
        setLoaded({ status: "failed", error: errorOf(reason) });
      }
      return null;
    }
  }, []);

  useEffect(() => {
    let current = true;
    let retry: number | null = null;
    const later = () => {
      if (current) {
        retry = window.setTimeout(round, RETRY_AFTER_MS);
      }
    };
    const round = () => {
      void load().then((view) => {
        if (!current || view?.state === "noProject") {
          return;
        }
        if (view === null) {
          later();
          return;
        }
        // Also after 30 seconds without a change, so the times stay true.
        waitMeeting(view.revision).then(() => {
          if (current) {
            round();
          }
        }, later);
      });
    };
    round();
    return () => {
      current = false;
      asked.current += 1;
      if (retry !== null) {
        window.clearTimeout(retry);
      }
    };
  }, [load]);

  const reload = useCallback(async () => {
    await load();
  }, [load]);
  return { loaded, reload };
}

function Content({
  loaded,
  onReload,
}: {
  loaded: Loaded;
  onReload: () => Promise<void>;
}) {
  const [, navigate] = useLocation();
  if (loaded.status === "loading") {
    return <LoadingState label="Loading agents…" />;
  }
  if (loaded.status === "failed") {
    return (
      <ErrorState
        title="Agents could not be shown"
        description={commandErrorMessage(loaded.error)}
        action={<Button onClick={() => void onReload()}>Try again</Button>}
      />
    );
  }
  const { view } = loaded;
  if (view.state === "noProject") {
    return (
      <EmptyState
        icon={MessagesSquare}
        title="No project is open"
        description="Agents such as Claude Code or Codex work with the project that is open in Liurium."
        action={
          <Button
            onClick={() => {
              navigate("/projects");
            }}
          >
            Go to Projects
          </Button>
        }
      />
    );
  }
  return (
    <div className={styles.content}>
      <AgentSwitch
        project={view.project}
        name={view.name}
        allowed={view.allowed}
        onChanged={onReload}
      />
      {view.allowed && <Connected agents={view.agents} />}
      {view.allowed && <Connect helper={view.helper} />}
    </div>
  );
}

function AgentSwitch({
  project,
  name,
  allowed,
  onChanged,
}: {
  project: string;
  name: string;
  allowed: boolean;
  onChanged: () => Promise<void>;
}) {
  const labelId = useId();
  const hintId = useId();
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const change = (next: boolean) => {
    setBusy(true);
    setProblem(null);
    void allowAgents(project, next)
      .catch((reason: unknown) => {
        setProblem(
          `The switch was not changed. ${commandErrorMessage(errorOf(reason))}`,
        );
      })
      .then(onChanged)
      .finally(() => {
        setBusy(false);
      });
  };

  return (
    <div className={styles.switchRow}>
      <div className={styles.switchText}>
        <span id={labelId} className={styles.switchLabel}>
          Let agents work with {name}
        </span>
        <p id={hintId} className={styles.hint}>
          Claude Code, Codex and others that run in this project’s folder can
          then read all its notes and tasks without asking each time. What they
          read goes to the AI service behind them.
        </p>
      </div>
      <Switch
        labelledBy={labelId}
        describedBy={hintId}
        checked={allowed}
        disabled={busy}
        onChange={change}
      />
      {problem !== null && (
        <p role="alert" className={styles.problem}>
          {problem}
        </p>
      )}
    </div>
  );
}

/** What an agent did last, in the words of the app. */
const toolNames: Partial<Record<string, string>> = {
  project_info: "Looked at the project",
  list_tasks: "Listed the tasks",
  read_task: "Read a task",
  list_notes: "Listed the notes",
  read_note: "Read a note",
  search_notes: "Searched the notes",
  note_links: "Followed a note’s links",
  list_tags: "Listed the tags",
};

function Connected({ agents }: { agents: MeetingAgent[] }) {
  const headingId = useId();
  const now = new Date();
  return (
    <section aria-labelledby={headingId} className={styles.section}>
      <h2 id={headingId} className={styles.title}>
        Connected now
      </h2>
      {agents.length === 0 ? (
        <p className={styles.hint}>
          No agent is connected. One shows up here when it starts a session in
          the project’s folder.
        </p>
      ) : (
        <ul className={styles.agents}>
          {agents.map((agent) => (
            <li key={agent.id} className={styles.agent}>
              <span>
                <span className={styles.agentName}>{agent.name}</span>{" "}
                <span className={styles.hint}>{agent.version}</span>
              </span>
              <span className={styles.hint}>
                {agent.lastTool === null || agent.lastMs === null
                  ? `Connected ${ago(new Date(agent.sinceMs), now)}`
                  : `${toolNames[agent.lastTool] ?? agent.lastTool}, ${ago(new Date(agent.lastMs), now)}`}
              </span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function Connect({ helper }: { helper: string | null }) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className={styles.section}>
      <h2 id={headingId} className={styles.title}>
        Connect an agent
      </h2>
      {helper === null ? (
        <p role="alert" className={styles.problem}>
          Liurium could not open its connection for agents. Restart Liurium to
          try again.
        </p>
      ) : (
        <>
          <p className={styles.hint}>
            Needed once on this computer, for all projects. Then start a new
            session in the project’s folder while Liurium is running.
          </p>
          <div className={styles.programs}>
            {connectSteps(helper).map((step) => (
              <div key={step.program} className={styles.program}>
                <h3 className={styles.programName}>{step.program}</h3>
                <p className={styles.hint}>{step.hint}</p>
                <CopyBlock text={step.text} what={step.program} />
              </div>
            ))}
          </div>
        </>
      )}
    </section>
  );
}

function CopyBlock({ text, what }: { text: string; what: string }) {
  const [result, setResult] = useState<"copied" | "failed" | null>(null);
  const copy = () => {
    navigator.clipboard.writeText(text).then(
      () => {
        setResult("copied");
      },
      () => {
        setResult("failed");
      },
    );
  };
  return (
    <>
      <div className={styles.copy}>
        <pre className={styles.code}>{text}</pre>
        <Button size="sm" aria-label={`Copy for ${what}`} onClick={copy}>
          Copy
        </Button>
      </div>
      <p role="status" className={styles.hint}>
        {result === "copied" && "Copied."}
        {result === "failed" &&
          "Could not copy. Select the text and press Ctrl + C."}
      </p>
    </>
  );
}
