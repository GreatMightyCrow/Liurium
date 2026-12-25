import { useEffect, useState } from "react";
import {
  getCurrentProject,
  sessionList,
  waitSessions,
} from "../../lib/ipc/commands";

/** After a failed call. */
const RETRY_AFTER_MS = 5000;
/** Without an open project, when to look again. */
const LOOK_AGAIN_MS = 30000;

/** Whether a session of the open project waits for the user's answer (M5-019), for the
 *  sidebar on every page. Rust answers the waiting call when a session changed, and
 *  after 30 seconds, which also finds another open project. */
export function useWaiting(): boolean {
  const [waiting, setWaiting] = useState(false);

  useEffect(() => {
    let current = true;
    let timer: number | null = null;
    const later = (ms: number) => {
      if (current) {
        timer = window.setTimeout(round, ms);
      }
    };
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
            later(LOOK_AGAIN_MS);
            return;
          }
          return sessionList(open.project.id).then(({ sessions, revision }) => {
            if (!current) {
              return;
            }
            setWaiting(sessions.some(({ phase }) => phase === "waiting"));
            return waitSessions(revision).then(round);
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
