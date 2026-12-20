import { type ReactNode, useCallback, useRef, useState } from "react";
import { stopSessions } from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { Dialog, DialogClose } from "../../ui/Dialog";
import { type LeaveProject, LeaveProjectContext } from "./leaveProject";
import { errorOf } from "./useMeeting";

// The question before the open project changes or Liurium restarts while agents'
// sessions are open (M5-007). Rust refuses both by itself; this only asks, stops the
// sessions and tries again.
export function StopSessions({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const answer = useRef<((stop: boolean) => void) | null>(null);

  const answered = (stop: boolean) => {
    setOpen(false);
    answer.current?.(stop);
    answer.current = null;
  };

  const leave = useCallback<LeaveProject>(async (action) => {
    try {
      return await action();
    } catch (reason) {
      if (errorOf(reason).kind !== "sessionsRunning") {
        throw reason;
      }
    }
    const stop = await new Promise<boolean>((resolve) => {
      // A question nobody answered yet gives way.
      answer.current?.(false);
      answer.current = resolve;
      setOpen(true);
    });
    if (!stop) {
      return null;
    }
    await stopSessions();
    return action();
  }, []);

  return (
    <LeaveProjectContext value={leave}>
      {children}
      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (!next) {
            answered(false);
          }
        }}
        title="Stop agent sessions?"
        description="An agent session is still open in this project. To go on, Liurium stops every open session."
        actions={
          <>
            <DialogClose>Cancel</DialogClose>
            <Button
              variant="danger"
              onClick={() => {
                answered(true);
              }}
            >
              Stop sessions and continue
            </Button>
          </>
        }
      />
    </LeaveProjectContext>
  );
}
