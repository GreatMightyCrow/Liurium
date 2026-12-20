import { createContext, useContext } from "react";

/** Runs something that Rust refuses while agents' sessions are open: changing the
 *  project or restarting. Answers `null` when the user lets the sessions go on. */
export type LeaveProject = <T>(action: () => Promise<T>) => Promise<T | null>;

/** Asks with the dialog of `StopSessions`; without it (tests) the refusal comes back. */
export const LeaveProjectContext = createContext<LeaveProject>((action) =>
  action(),
);

export function useLeaveProject(): LeaveProject {
  return useContext(LeaveProjectContext);
}
