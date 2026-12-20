import { useCallback, useEffect, useRef, useState } from "react";
import {
  type SessionEntry,
  type SessionInfo,
  sessionList,
  sessionView,
  waitSessions,
} from "../../lib/ipc/commands";
import type { CommandError } from "../../lib/ipc/errors";
import { errorOf } from "./useMeeting";

/** After a failed call. */
const RETRY_AFTER_MS = 5000;
/** As many as Rust keeps of a session. */
export const MOST_ENTRIES = 2000;

export interface Sessions {
  /** The newest first; `null` until they were read once. */
  sessions: readonly SessionInfo[] | null;
  /** Grows when any session changed; `useSession` reads again then. */
  revision: number;
  /** Why they could not be read; what was read before stays. */
  error: CommandError | null;
  reload: () => void;
}

/** The sessions of the open project, kept current: Rust answers the waiting call when
 *  one changed, and after 30 seconds, so the times stay true. */
export function useSessions(project: string): Sessions {
  const [list, setList] = useState<Omit<Sessions, "reload">>({
    sessions: null,
    revision: 0,
    error: null,
  });
  /** Only the newest answer counts. */
  const asked = useRef(0);

  const load = useCallback(async (): Promise<number | null> => {
    asked.current += 1;
    const mine = asked.current;
    try {
      const next = await sessionList(project);
      if (mine === asked.current) {
        setList({ ...next, error: null });
      }
      return next.revision;
    } catch (reason) {
      if (mine === asked.current) {
        setList((last) => ({ ...last, error: errorOf(reason) }));
      }
      return null;
    }
  }, [project]);

  useEffect(() => {
    let current = true;
    let retry: number | null = null;
    const later = () => {
      if (current) {
        retry = window.setTimeout(round, RETRY_AFTER_MS);
      }
    };
    const round = () => {
      void load().then((revision) => {
        if (!current) {
          return;
        }
        if (revision === null) {
          later();
          return;
        }
        waitSessions(revision).then(() => {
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

  const reload = useCallback(() => {
    void load();
  }, [load]);
  return { ...list, reload };
}

export interface SessionTalk {
  info: SessionInfo;
  entries: readonly SessionEntry[];
  /** How many the page let go of before the first one. */
  first: number;
  /** The beginning is gone: a session keeps only so much. */
  cut: boolean;
}

/** What happened in one session. Only what is new is asked for, one question at a time,
 *  so nothing shows twice. Use a `key` when the session changes. */
export function useSession(
  id: number,
  revision: number,
): {
  talk: SessionTalk | null;
  error: CommandError | null;
  reload: () => void;
} {
  const [talk, setTalk] = useState<SessionTalk | null>(null);
  const [error, setError] = useState<CommandError | null>(null);
  const seen = useRef(0);
  const reading = useRef(false);
  const again = useRef(false);
  const shown = useRef(true);

  const read = useCallback(() => {
    if (reading.current) {
      again.current = true;
      return;
    }
    reading.current = true;
    const ask = () => {
      again.current = false;
      void sessionView(id, seen.current)
        .then(
          (view) => {
            const missed = view.dropped > seen.current;
            seen.current = view.seen;
            setError(null);
            setTalk((last) => {
              const all = [...(last?.entries ?? []), ...view.entries];
              return {
                info: view.info,
                entries: all.slice(-MOST_ENTRIES),
                first:
                  (last?.first ?? 0) + Math.max(0, all.length - MOST_ENTRIES),
                cut:
                  (last?.cut ?? false) || missed || all.length > MOST_ENTRIES,
              };
            });
          },
          (reason: unknown) => {
            setError(errorOf(reason));
          },
        )
        .then(() => {
          if (again.current && shown.current) {
            ask();
          } else {
            reading.current = false;
          }
        });
    };
    ask();
  }, [id]);

  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);
  useEffect(() => {
    read();
  }, [read, revision]);

  return { talk, error, reload: read };
}
