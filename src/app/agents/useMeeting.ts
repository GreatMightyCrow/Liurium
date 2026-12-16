import { useCallback, useEffect, useRef, useState } from "react";
import {
  type MeetingView,
  meetingView,
  waitMeeting,
} from "../../lib/ipc/commands";
import { type CommandError, CommandFailure } from "../../lib/ipc/errors";

/** After a failed call, for example while the app data folder is unusable. */
const RETRY_AFTER_MS = 5000;

export type Meeting =
  | { status: "loading" }
  | { status: "failed"; error: CommandError }
  | { status: "ready"; view: MeetingView };

export function errorOf(reason: unknown): CommandError {
  return reason instanceof CommandFailure ? reason.error : { kind: "internal" };
}

/** The meeting place of the open project, kept current: Rust answers the waiting call
 *  when something changed, posts included. */
export function useMeeting(): {
  meeting: Meeting;
  reload: () => Promise<void>;
} {
  const [meeting, setMeeting] = useState<Meeting>({ status: "loading" });
  /** Only the newest answer counts; an older one may arrive after it. */
  const asked = useRef(0);

  const load = useCallback(async (): Promise<MeetingView | null> => {
    asked.current += 1;
    const mine = asked.current;
    try {
      const view = await meetingView();
      if (mine === asked.current) {
        setMeeting({ status: "ready", view });
      }
      return view;
    } catch (reason) {
      if (mine === asked.current) {
        setMeeting({ status: "failed", error: errorOf(reason) });
      }
      return null;
    }
  }, []);

  useEffect(() => {
    let current = true;
    let retry: number | null = null;
    const later = () => {
      if (current) {
        retry = window.setTimeout(round, RETRY_AFTER_MS);
      }
    };
    const round = () => {
      void load().then((view) => {
        if (!current || view?.state === "noProject") {
          return;
        }
        if (view === null) {
          later();
          return;
        }
        // Also after 30 seconds without a change, so the times stay true.
        waitMeeting(view.revision).then(() => {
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

  const reload = useCallback(async () => {
    await load();
  }, [load]);
  return { meeting, reload };
}
