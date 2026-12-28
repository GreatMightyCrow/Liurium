import { MessagesSquare } from "lucide-react";
import { type ReactNode, useEffect, useId, useState } from "react";
import { useLocation } from "wouter";
import {
  allowAgents,
  allowWaking,
  getCurrentProject,
  type MeetingView,
  type TaskName,
} from "../lib/ipc/commands";
import { Button } from "../ui/Button";
import { Divider } from "../ui/Divider";
import { PageHeader } from "../ui/PageHeader";
import { EmptyState, ErrorState, LoadingState } from "../ui/StateView";
import { Switch } from "../ui/Switch";
import styles from "./AgentsPage.module.css";
import { AgentPanel } from "./agents/AgentPanel";
import { Composer } from "./agents/Composer";
import { ConnectDialog } from "./agents/ConnectDialog";
import { lastId } from "./agents/conversation";
import { newBookmark } from "./agents/Log";
import { Session } from "./agents/Session";
import { clearSessionRequest, sessionRequest } from "./agents/sessionRequest";
import { StartSession } from "./agents/StartSession";
import { Talk } from "./agents/Talk";
import { TaskThread } from "./agents/TaskThread";
import { useConversation } from "./agents/useConversation";
import { errorOf, useMeeting } from "./agents/useMeeting";
import { useSession, useSessions } from "./agents/useSessions";
import { commandErrorMessage } from "./commandErrorMessage";
import { useColumn } from "./layoutChoice";
import { requestTask } from "./tasks/taskRequest";

type Ready = Extract<MeetingView, { state: "ready" }>;

// Agents outside Liurium, such as Claude Code or Codex in VS Code (M5-012), and what
// they and the user write to each other (M5-014, draft 9): one chat for everyone, in
// which every task has its thread. A thread takes the chat's place, and so does a session
// that the user starts here (M5-007); the lists of all of them stay beside it.
export function AgentsPage() {
  const { meeting, reload } = useMeeting();
  const [, navigate] = useLocation();
  if (meeting.status === "loading") {
    return (
      <Page>
        <LoadingState label="Loading agents…" />
      </Page>
    );
  }
  if (meeting.status === "failed") {
    return (
      <Page>
        <ErrorState
          title="Agents could not be shown"
          description={commandErrorMessage(meeting.error)}
          action={<Button onClick={() => void reload()}>Try again</Button>}
        />
      </Page>
    );
  }
  const { view } = meeting;
  if (view.state === "noProject") {
    return (
      <Page>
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
      </Page>
    );
  }
  return <Project key={view.project} view={view} onChanged={reload} />;
}

function Page({
  actions,
  children,
}: {
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className={styles.page}>
      <PageHeader title="Agents" actions={actions} />
      <div className={styles.content}>{children}</div>
    </div>
  );
}

function Project({
  view,
  onChanged,
}: {
  view: Ready;
  onChanged: () => Promise<void>;
}) {
  const [, navigate] = useLocation();
  const [problem, setProblem] = useState<string | null>(null);
  const meaningId = useId();
  // Read on while a thread is open, so the way back can say what is new.
  const chat = useConversation(view.project, null, view.revision);
  const { conversation, error } = chat;
  const [bookmark] = useState(newBookmark);
  const [panelColumn, panelWidth] = useColumn("agents-panel");
  const [thread, setThread] = useState<TaskName | null>(null);
  /** The last post in the chat when the reader left it. */
  const [read, setRead] = useState(0);
  const [cameFrom, setCameFrom] = useState<string | null>(null);
  const { allowed, helper } = view;
  const names = allowed ? view.agents.map(({ name }) => name) : [];
  const {
    sessions,
    revision,
    error: sessionsError,
    reload,
  } = useSessions(view.project);
  const [session, setSession] = useState<number | null>(null);
  const opened = useSession(session, revision);
  // Only one session may change files, until all of it has ended (T21).
  const editing =
    sessions?.some(
      ({ level, endedMs }) => level !== "readOnly" && endedMs === null,
    ) ?? false;
  const folder = useFolder(view.project);
  // A task's text may wait here (M5-007). It is only shown, never sent by itself.
  const [asked] = useState(sessionRequest);
  useEffect(clearSessionRequest, []);
  const [starting, setStarting] = useState(asked !== null);
  const [text, setText] = useState(asked ?? "");
  const openTask = (id: string) => {
    requestTask(id);
    navigate("/tasks");
  };
  const posts = conversation?.posts ?? [];
  const threads = conversation?.threads ?? [];
  const openThread = (task: TaskName) => {
    if (thread === null && session === null) {
      setRead(lastId(posts));
    }
    setSession(null);
    setThread(task);
  };
  const openSession = (id: number) => {
    if (thread === null && session === null) {
      setRead(lastId(posts));
    }
    setThread(null);
    setSession(id);
  };
  const silent =
    conversation !== null &&
    posts.length + threads.length + conversation.changes.length === 0;
  // Switched off and nothing to read: only what the switch means.
  const meaning = !allowed && (conversation === null ? error === null : silent);
  // Sessions do not need the switch, which is for agents from elsewhere.
  const alone =
    meaning && session === null && (sessions === null || sessions.length === 0);
  const explained = (
    <div id={meaningId} className={styles.meaning}>
      <p>
        Switched on, Claude Code, Codex and other agents that run in this
        project’s folder can work with {view.name} without asking each time:
      </p>
      <ul>
        <li>read all its notes and tasks,</li>
        <li>
          add, change and move notes, and put them in the project’s trash,
        </li>
        <li>
          add, change and move tasks and columns, but never delete a task for
          good,
        </li>
        <li>write to each other and to you on this page.</li>
      </ul>
      <p>
        What they read goes to the AI service behind them. Before an agent’s
        first change Liurium keeps a copy of the tasks, and before each change
        to a note the text it had, so you can restore it here.
      </p>
      <p>
        A session you start here with New session does not need this switch.
      </p>
    </div>
  );

  return (
    <Page
      actions={
        <>
          <AgentSwitch
            view={view}
            describedBy={meaning ? meaningId : undefined}
            onProblem={setProblem}
            onChanged={onChanged}
          />
          {allowed && helper !== null && <ConnectDialog helper={helper} />}
          <Button
            variant="primary"
            size="sm"
            onClick={() => {
              setStarting(true);
            }}
          >
            New session
          </Button>
        </>
      }
    >
      {problem !== null && (
        <p role="alert" className={styles.problem}>
          {problem}
        </p>
      )}
      {allowed && helper === null && (
        <p role="alert" className={styles.problem}>
          Liurium could not open its connection for agents. Restart Liurium to
          try again.
        </p>
      )}
      <StartSession
        open={starting}
        onOpenChange={setStarting}
        project={view.project}
        folder={folder}
        editing={editing}
        text={text}
        onText={setText}
        onStarted={(id) => {
          setText("");
          openSession(id);
          reload();
        }}
      />
      {alone ? (
        explained
      ) : (
        <div className={styles.columns} {...panelWidth}>
          <div className={styles.conversation}>
            {session !== null ? (
              <Session
                key={session}
                id={session}
                info={sessions?.find(({ id }) => id === session)}
                open={opened}
                folder={folder}
                backLabel={meaning ? "Back" : "Back to chat"}
                onBack={() => {
                  setCameFrom(null);
                  setSession(null);
                }}
              />
            ) : thread === null && meaning ? (
              <div className={styles.explained}>{explained}</div>
            ) : thread === null ? (
              <>
                <Talk
                  project={view.project}
                  label="Chat"
                  state={chat}
                  emptyTitle="Nothing written yet"
                  emptyText="Agents and you write to each other here. An agent reads new posts when it looks here next, so an answer can take a while."
                  bookmark={bookmark}
                  onOpenThread={({ task }) => {
                    openThread(task);
                  }}
                  cameFrom={cameFrom}
                />
                {allowed && (
                  <Composer
                    place={`${view.project}/`}
                    label="Write to everyone"
                    names={names}
                    send={(text) => chat.send(text, null)}
                  />
                )}
              </>
            ) : (
              <TaskThread
                key={thread.id}
                project={view.project}
                task={thread}
                thread={threads.find(({ task }) => task.id === thread.id)}
                revision={view.revision}
                writing={allowed}
                names={names}
                newInChat={
                  posts.filter(
                    ({ id, author }) => id > read && author !== "you",
                  ).length
                }
                onBack={() => {
                  setCameFrom(thread.id);
                  setThread(null);
                }}
                onOpenTask={openTask}
              />
            )}
          </div>
          <Divider label="Panel width" column={panelColumn} of="after" />
          <AgentPanel
            sessions={sessions}
            sessionsFailed={sessionsError !== null}
            openSession={session}
            onOpenSession={openSession}
            changed={session === null ? null : (opened.talk?.changed ?? null)}
            onRestored={opened.reload}
            agents={allowed ? view.agents : null}
            waking={view.waking}
            wakeSwitch={
              <WakeSwitch
                view={view}
                onProblem={setProblem}
                onChanged={onChanged}
              />
            }
            threads={threads}
            open={thread?.id ?? null}
            onOpen={openThread}
          />
        </div>
      )}
    </Page>
  );
}

/** The folder sessions read; `null` until it is known. */
function useFolder(project: string): string | null {
  const [folder, setFolder] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    getCurrentProject().then(
      (open) => {
        if (current && open.state === "open" && open.project.id === project) {
          setFolder(open.project.folder);
        }
      },
      () => {
        // The dialog and the session then name the project without its folder.
      },
    );
    return () => {
      current = false;
    };
  }, [project]);
  return folder;
}

function AgentSwitch({
  view,
  describedBy,
  onProblem,
  onChanged,
}: {
  view: Ready;
  describedBy: string | undefined;
  onProblem: (problem: string | null) => void;
  onChanged: () => Promise<void>;
}) {
  const labelId = useId();
  const [busy, setBusy] = useState(false);

  const change = (next: boolean) => {
    setBusy(true);
    onProblem(null);
    void allowAgents(view.project, next)
      .catch((reason: unknown) => {
        onProblem(
          `The switch was not changed. ${commandErrorMessage(errorOf(reason))}`,
        );
      })
      .then(onChanged)
      .finally(() => {
        setBusy(false);
      });
  };

  return (
    <>
      <span id={labelId} className={styles.switchLabel}>
        Agents may work with {view.name}
      </span>
      <Switch
        labelledBy={labelId}
        describedBy={describedBy}
        checked={view.allowed}
        disabled={busy}
        onChange={change}
      />
    </>
  );
}

/** Whether a mention in the chat wakes an agent in its own program (M5-020). */
function WakeSwitch({
  view,
  onProblem,
  onChanged,
}: {
  view: Ready;
  onProblem: (problem: string | null) => void;
  onChanged: () => Promise<void>;
}) {
  const labelId = useId();
  const meaningId = useId();
  const [busy, setBusy] = useState(false);
  const paused = view.wakePausedUntilMs;

  const change = (next: boolean) => {
    setBusy(true);
    onProblem(null);
    void allowWaking(view.project, next)
      .catch((reason: unknown) => {
        onProblem(
          `The switch was not changed. ${commandErrorMessage(errorOf(reason))}`,
        );
      })
      .then(onChanged)
      .finally(() => {
        setBusy(false);
      });
  };

  return (
    <div className={styles.wake}>
      <div className={styles.wakeRow}>
        <span id={labelId} className={styles.wakeLabel}>
          Mentions wake agents
        </span>
        <Switch
          labelledBy={labelId}
          describedBy={meaningId}
          checked={view.waking}
          disabled={busy}
          onChange={change}
        />
      </div>
      <p id={meaningId} className={styles.wakeHint}>
        Write @ and an agent’s name, and Claude Code goes on in its own window,
        if it has Liurium’s wake hook (Connect an agent). Each wake costs a turn
        of that agent.
      </p>
      {view.waking && paused !== null && (
        <p role="status" className={styles.wakeHint}>
          Agents woke each other often. Until{" "}
          {new Date(paused).toLocaleTimeString([], {
            hour: "2-digit",
            minute: "2-digit",
          })}{" "}
          only your mentions wake them.
        </p>
      )}
    </div>
  );
}
