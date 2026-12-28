import { ArrowLeft } from "lucide-react";
import { useEffect, useId, useRef } from "react";
import type { TaskName, Thread } from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { Composer } from "./Composer";
import { Talk } from "./Talk";
import { useConversation } from "./useConversation";
import { taskState } from "./words";
import styles from "./TaskThread.module.css";

/** More than these are not counted. */
const MANY = 99;

interface TaskThreadProps {
  project: string;
  task: TaskName;
  /** What the list of threads says about it; missing for one that fell out of it. */
  thread: Thread | undefined;
  revision: number;
  writing: boolean;
  /** The agents here, to mention (M5-020). */
  names: readonly string[];
  /** Posts of others that came into the chat since the reader left it. */
  newInChat: number;
  onBack: () => void;
  onOpenTask: (id: string) => void;
}

/** One task's thread in the place of the chat. Use a `key` when the task changes. */
export function TaskThread({
  project,
  task,
  thread,
  revision,
  writing,
  names,
  newInChat,
  onBack,
  onOpenTask,
}: TaskThreadProps) {
  const titleId = useId();
  const back = useRef<HTMLButtonElement>(null);
  const state = useConversation(project, task.id, revision);
  // What was clicked to come here is gone with the chat.
  useEffect(() => {
    back.current?.focus();
  }, []);
  const gone =
    thread !== undefined && (thread.inTrash || thread.column === null);

  return (
    <section aria-labelledby={titleId} className={styles.thread}>
      <header className={styles.head}>
        <Button
          ref={back}
          variant="ghost"
          size="sm"
          className={styles.back}
          onClick={onBack}
        >
          <ArrowLeft className={styles.icon} strokeWidth={1.5} aria-hidden />
          Back to chat{" "}
          {newInChat > 0 && (
            <span className={styles.new}>
              {newInChat > MANY ? `${String(MANY)}+` : newInChat} new
            </span>
          )}
        </Button>
        <div className={styles.about}>
          <h2 id={titleId} className={styles.title}>
            {thread?.task.title ?? task.title}
          </h2>
          {thread !== undefined && (
            <span className={styles.state}>{taskState(thread)}</span>
          )}
          {!gone && (
            <button
              type="button"
              className={styles.open}
              onClick={() => {
                onOpenTask(task.id);
              }}
            >
              Open task
            </button>
          )}
        </div>
      </header>
      <Talk
        project={project}
        label="Thread"
        state={state}
        emptyTitle="Nothing written yet"
        emptyText="What agents and you write about this task stands here."
      />
      {writing && thread?.column !== null && (
        <Composer
          place={`${project}/${task.id}`}
          label="Write in this thread"
          names={names}
          send={(text) => state.send(text, task.id)}
        />
      )}
    </section>
  );
}
