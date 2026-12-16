import { useCallback, useEffect, useState } from "react";
import { chatRoom, chatWrite } from "../../lib/ipc/commands";
import type { CommandError } from "../../lib/ipc/errors";
import {
  type Conversation,
  firstId,
  withEarlier,
  withNewest,
} from "./conversation";
import { errorOf } from "./useMeeting";

export interface ConversationState {
  /** `null` until it was read once. */
  conversation: Conversation | null;
  /** Why it could not be read; what was read before stays. */
  error: CommandError | null;
  reload: () => void;
  showEarlier: () => Promise<void>;
  /** Writes as the user; answers with why it could not be written. */
  send: (text: string, task: string | null) => Promise<CommandError | null>;
}

/** The project's posts, or those about one task. `revision` grows when there may be
 *  more. Use a `key` when project or task change. */
export function useConversation(
  project: string,
  task: string | null,
  revision: number,
): ConversationState {
  const [conversation, setConversation] = useState<Conversation | null>(null);
  const [error, setError] = useState<CommandError | null>(null);

  // An answer is never dropped for a newer question, or a busy agent would keep the
  // page from showing anything; `withNewest` sorts out what comes late.
  const reload = useCallback(() => {
    chatRoom(project, task, null).then(
      (room) => {
        setError(null);
        setConversation((known) => withNewest(known, room));
      },
      (reason: unknown) => {
        setError(errorOf(reason));
      },
    );
  }, [project, task]);

  useEffect(() => {
    reload();
  }, [reload, revision]);

  const first = firstId(conversation?.posts ?? []);
  const showEarlier = useCallback(async () => {
    if (first === 0) {
      return;
    }
    try {
      const room = await chatRoom(project, task, first);
      setError(null);
      setConversation((known) => known && withEarlier(known, room));
    } catch (reason) {
      setError(errorOf(reason));
    }
  }, [project, task, first]);

  const send = useCallback(
    async (text: string, about: string | null) => {
      try {
        await chatWrite(project, text, about);
        // Read again rather than added, as others may have written just before.
        reload();
        return null;
      } catch (reason) {
        return errorOf(reason);
      }
    },
    [project, reload],
  );

  return { conversation, error, reload, showEarlier, send };
}
