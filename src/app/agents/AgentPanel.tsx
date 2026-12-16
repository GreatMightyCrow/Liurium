import { type ReactNode, useId } from "react";
import type { MeetingAgent, TaskName, Thread } from "../../lib/ipc/commands";
import { ago } from "../ago";
import { AgentTile } from "./AgentTile";
import { taskState, toolNames } from "./words";
import styles from "./AgentPanel.module.css";

interface AgentPanelProps {
  /** `null` while the switch is off. */
  agents: readonly MeetingAgent[] | null;
  threads: readonly Thread[];
  /** The task whose thread is shown. */
  open: string | null;
  onOpen: (task: TaskName) => void;
}

/** Beside the chat and every thread: who is here and doing what, and all threads. */
export function AgentPanel({ agents, threads, open, onOpen }: AgentPanelProps) {
  const now = new Date();
  return (
    <div className={styles.panel}>
      {agents !== null && (
        <Section title="Here now">
          {agents.length === 0 ? (
            <p className={styles.hint}>
              No agent is connected. One shows up here when it starts a session
              in the project’s folder.
            </p>
          ) : (
            <ul className={styles.agents}>
              {agents.map((agent) => (
                <Agent key={agent.id} agent={agent} now={now} onOpen={onOpen} />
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
  now,
  onOpen,
}: {
  agent: MeetingAgent;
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
      </span>
    </li>
  );
}
