import { MessagesSquare } from "lucide-react";
import type { Thread } from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { EmptyState, ErrorState, LoadingState } from "../../ui/StateView";
import { type Bookmark, Log } from "./Log";
import type { ConversationState } from "./useConversation";
import styles from "./Talk.module.css";

/** The chat or a thread, or why there is nothing to see of it. */
export function Talk({
  project,
  label,
  state: { conversation, error, reload, showEarlier },
  emptyTitle,
  emptyText,
  ...log
}: {
  project: string;
  label: string;
  state: ConversationState;
  emptyTitle: string;
  emptyText: string;
  bookmark?: Bookmark;
  onOpenThread?: (thread: Thread) => void;
  cameFrom?: string | null;
}) {
  const failed = error !== null;
  if (conversation === null) {
    return (
      <div className={styles.state}>
        {failed ? (
          <ErrorState
            title="The posts could not be loaded"
            description="Agents may still be connected; only this list is missing."
            action={<Button onClick={reload}>Try again</Button>}
          />
        ) : (
          <LoadingState label="Loading posts…" />
        )}
      </div>
    );
  }
  const { posts, changes, threads } = conversation;
  return (
    <>
      {failed && (
        <p role="alert" className={styles.problem}>
          The newest posts could not be loaded.
        </p>
      )}
      {posts.length + changes.length + threads.length === 0 ? (
        <div className={styles.state}>
          <EmptyState
            icon={MessagesSquare}
            title={emptyTitle}
            description={emptyText}
          />
        </div>
      ) : (
        <Log
          project={project}
          label={label}
          conversation={conversation}
          showEarlier={showEarlier}
          {...log}
        />
      )}
    </>
  );
}
