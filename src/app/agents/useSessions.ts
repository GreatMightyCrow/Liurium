import { useCallback, useEffect, useRef, useState } from "react";
import {
  type SessionChangedFile,
  type SessionEntry,
  type SessionInfo,
  type SessionQuestion,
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
  /** Open now, oldest first (M5-019). */
  questions: readonly SessionQuestion[];
  /** The files it changed, which "Restore" brings back. */
  changed: readonly SessionChangedFile[];
}

export interface OpenSession {
  /** `null` until read once, and while no session is open. */
  talk: SessionTalk | null;
  error: CommandError | null;
  reload: () => void;
}

/** What happened in the open session, `null` for none. Only what is new is asked for,
 *  one question at a time, so nothing shows twice; another session starts afresh. */
export function useSession(id: number | null, revision: number): OpenSession {
  const [state, setState] = useState<{
    id: number | null;
    talk: SessionTalk | null;
    error: CommandError | null;
  }>({ id, talk: null, error: null });
  const seen = useRef(0);
  const reading = useRef(false);
  const again = useRef(false);
  /** Grows whenever the page starts afresh; an answer for an older round counts not. */
  const round = useRef(0);
  // Another session: nothing of the last one stays.
  if (state.id !== id) {
    setState({ id, talk: null, error: null });
  }

  const read = useCallback(() => {
    if (id === null) {
      return;
    }
    if (reading.current) {
      again.current = true;
      return;
    }
    reading.current = true;
    const mine = round.current;
    const ask = () => {
      again.current = false;
      void sessionView(id, seen.current)
        .then(
          (view) => {
            if (mine !== round.current) {
              return;
            }
            const missed = view.dropped > seen.current;
            seen.current = view.seen;
            setState((last) => {
              const before = last.id === id ? last.talk : null;
              const all = [...(before?.entries ?? []), ...view.entries];
              return {
                id,
                error: null,
                talk: {
                  info: view.info,
                  entries: all.slice(-MOST_ENTRIES),
                  first:
                    (before?.first ?? 0) +
                    Math.max(0, all.length - MOST_ENTRIES),
                  cut:
                    (before?.cut ?? false) ||
                    missed ||
                    all.length > MOST_ENTRIES,
                  questions: view.questions,
                  changed: view.changed,
                },
              };
            });
          },
          (reason: unknown) => {
            if (mine === round.current) {
              setState((last) =>
                last.id === id ? { ...last, error: errorOf(reason) } : last,
              );
            }
          },
        )
        .then(() => {
          if (mine !== round.current) {
            return;
          }
          if (again.current) {
            ask();
          } else {
            reading.current = false;
          }
        });
    };
    ask();
  }, [id]);

  useEffect(() => {
    round.current += 1;
    seen.current = 0;
    again.current = false;
    reading.current = false;
    return () => {
      round.current += 1;
    };
  }, [id]);
  useEffect(() => {
    read();
  }, [read, revision]);

  const mine = state.id === id;
  return {
    talk: mine ? state.talk : null,
    error: mine ? state.error : null,
    reload: read,
  };
}
