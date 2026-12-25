import { useEffect, useState } from "react";
import {
  getCurrentProject,
  sessionList,
  waitSessions,
} from "../../lib/ipc/commands";

/** After a failed call. */
const RETRY_AFTER_MS = 5000;

/** Whether a session of the open project waits for the user's answer (M5-019), for the
 *  sidebar on every page. Rust answers the waiting call when any session changed, and
 *  after 30 seconds. A session starts only in an open project, so without one the
 *  waiting call alone is enough to notice a project opened later. */
export function useWaiting(): boolean {
  const [waiting, setWaiting] = useState(false);

  useEffect(() => {
    let current = true;
    let timer: number | null = null;
    let seen = 0;
    const later = (ms: number) => {
      if (current) {
        timer = window.setTimeout(round, ms);
      }
    };
    const next = () =>
      waitSessions(seen).then((revision) => {
        seen = revision;
        round();
      });
    const failed = () => {
      // Nothing to show then; the page itself says what went wrong.
      if (current) {
        setWaiting(false);
        later(RETRY_AFTER_MS);
      }
    };
    const round = () => {
      getCurrentProject()
        .then((open) => {
          if (!current) {
            return;
          }
          if (open.state !== "open") {
            setWaiting(false);
            return next();
          }
          return sessionList(open.project.id).then(({ sessions, revision }) => {
            if (!current) {
              return;
            }
            seen = revision;
            setWaiting(sessions.some(({ phase }) => phase === "waiting"));
            return next();
          });
        })
        .catch(failed);
    };
    round();
    return () => {
      current = false;
      if (timer !== null) {
        window.clearTimeout(timer);
      }
    };
  }, []);

  return waiting;
}
