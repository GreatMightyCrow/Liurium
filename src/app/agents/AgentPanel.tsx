import { type ReactNode, useId } from "react";
import type {
  MeetingAgent,
  SessionChangedFile,
  SessionInfo,
  TaskName,
  Thread,
} from "../../lib/ipc/commands";
import { ago } from "../ago";
import { AgentTile } from "./AgentTile";
import { ChangedFiles } from "./ChangedFiles";
import { phaseNames } from "./sessionWords";
import { taskState, toolNames } from "./words";
import styles from "./AgentPanel.module.css";

interface AgentPanelProps {
  /** Started in Liurium; `null` until they were read. */
  sessions: readonly SessionInfo[] | null;
  sessionsFailed: boolean;
  /** The session that is shown. */
  openSession: number | null;
  onOpenSession: (id: number) => void;
  /** What the open session changed; `null` while none is open or read. */
  changed: readonly SessionChangedFile[] | null;
  onRestored: () => void;
  /** `null` while the switch is off. */
  agents: readonly MeetingAgent[] | null;
  /** Whether a mention wakes agents, and its switch (M5-020). */
  waking: boolean;
  wakeSwitch?: ReactNode;
  threads: readonly Thread[];
  /** The task whose thread is shown. */
  open: string | null;
  onOpen: (task: TaskName) => void;
}

/** Beside the chat, every thread and every session: the sessions, who is here and doing
 *  what, and all threads. */
export function AgentPanel({
  sessions,
  sessionsFailed,
  openSession,
  onOpenSession,
  changed,
  onRestored,
  agents,
  waking,
  wakeSwitch,
  threads,
  open,
  onOpen,
}: AgentPanelProps) {
  const now = new Date();
  return (
    <div className={styles.panel}>
      <Section title="Sessions">
        {sessionsFailed && (
          <p role="alert" className={styles.hint}>
            The sessions could not be loaded. Liurium tries again by itself.
          </p>
        )}
        {sessions?.length === 0 && (
          <p className={styles.hint}>
            None yet. With New session, Claude Code looks into this project and
            answers you here.
          </p>
        )}
        {sessions !== null && sessions.length > 0 && (
          <ul className={styles.threads}>
            {sessions.map((session) => (
              <li key={session.id}>
                <button
                  type="button"
                  className={styles.thread}
                  aria-current={session.id === openSession ? "true" : undefined}
                  onClick={() => {
                    onOpenSession(session.id);
                  }}
                >
                  <bdi className={styles.threadTitle}>{session.title}</bdi>{" "}
                  <span
                    className={styles.state}
                    data-waiting={session.phase === "waiting" ? "" : undefined}
                  >
                    {phaseNames[session.phase]}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </Section>
      {openSession !== null && changed !== null && changed.length > 0 && (
        <Section title="Changed by this session">
          <ChangedFiles
            session={openSession}
            files={changed}
            onRestored={onRestored}
          />
        </Section>
      )}
      {agents !== null && (
        <Section title="Here now">
          {wakeSwitch}
          {agents.length === 0 ? (
            <p className={styles.hint}>
              No agent is connected. One shows up here when it starts a session
              in the project’s folder.
            </p>
          ) : (
            <ul className={styles.agents}>
              {agents.map((agent) => (
                <Agent
                  key={agent.id}
                  agent={agent}
                  waking={waking}
                  now={now}
                  onOpen={onOpen}
                />
              ))}
            </ul>
          )}
        </Section>
      )}
      <Section title="Threads">
        {threads.length === 0 ? (
          <p className={styles.hint}>
            A task gets its thread when an agent takes it or somebody writes
            about it.
          </p>
        ) : (
          <ul className={styles.threads}>
            {threads.map((thread) => (
              <li key={thread.task.id}>
                <button
                  type="button"
                  className={styles.thread}
                  aria-current={thread.task.id === open ? "true" : undefined}
                  onClick={() => {
                    onOpen(thread.task);
                  }}
                >
                  <bdi className={styles.threadTitle}>{thread.task.title}</bdi>{" "}
                  <span className={styles.state}>{taskState(thread)}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </Section>
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className={styles.section}>
      <h2 id={headingId} className={styles.title}>
        {title}
      </h2>
      {children}
    </section>
  );
}

function Agent({
  agent,
  waking,
  now,
  onOpen,
}: {
  agent: MeetingAgent;
  waking: boolean;
  now: Date;
  onOpen: (task: TaskName) => void;
}) {
  const { task } = agent;
  const did =
    agent.lastTool === null
      ? "Connected"
      : (toolNames[agent.lastTool] ?? agent.lastTool);
  return (
    <li className={styles.agent}>
      <AgentTile name={agent.name} />
      <span className={styles.about}>
        <span className={styles.agentHead}>
          <span className={styles.agentName}>{agent.name}</span>{" "}
          <span className={styles.small}>
            {ago(new Date(agent.lastMs ?? agent.sinceMs), now)}
          </span>
        </span>
        {task !== null && (
          <button
            type="button"
            className={styles.task}
            onClick={() => {
              onOpen(task);
            }}
          >
            {task.title}
          </button>
        )}
        {/* Its own words; without any, what it did last. */}
        <span className={styles.hint}>{agent.activity ?? did}</span>
        {waking && agent.wakeable && (
          <span className={styles.hint}>Wakes when mentioned</span>
        )}
      </span>
    </li>
  );
}
