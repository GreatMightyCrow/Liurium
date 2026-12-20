import { useId } from "react";
import { Composer } from "./Composer";
import { Log } from "./Log";
import { useConversation } from "./useConversation";
import { useMeeting } from "./useMeeting";
import styles from "./Conversation.module.css";

/** A task's thread in its panel, the same as on the Agents page. Without agents and
 *  without posts it takes no room. */
export function TaskPosts({
  task,
  readOnly,
}: {
  task: string;
  readOnly: boolean;
}) {
  const { meeting } = useMeeting();
  if (meeting.status !== "ready" || meeting.view.state !== "ready") {
    return null;
  }
  const { project, allowed, revision } = meeting.view;
  return (
    <PostsOfTask
      key={`${project}/${task}`}
      project={project}
      task={task}
      revision={revision}
      writing={allowed && !readOnly}
    />
  );
}

function PostsOfTask({
  project,
  task,
  revision,
  writing,
}: {
  project: string;
  task: string;
  revision: number;
  writing: boolean;
}) {
  const headingId = useId();
  const { conversation, error, showEarlier, send } = useConversation(
    project,
    task,
    revision,
  );
  const empty =
    conversation === null ||
    conversation.posts.length + conversation.changes.length === 0;
  if (empty && !writing && error === null) {
    return null;
  }
  return (
    <section aria-labelledby={headingId} className={styles.inPanel}>
      <h3 id={headingId} className={styles.title}>
        Thread
      </h3>
      {error !== null && (
        <p role="alert" className={styles.problem}>
          The posts could not be loaded.
        </p>
      )}
      {!empty && (
        <Log
          project={project}
          label="Thread"
          conversation={conversation}
          showEarlier={showEarlier}
        />
      )}
      {writing && (
        <Composer
          place={`${project}/${task}`}
          label="Write in this thread"
          send={(text) => send(text, task)}
        />
      )}
    </section>
  );
}
