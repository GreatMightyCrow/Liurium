import { useState } from "react";
import { type AgentChange, restoreNote } from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { Dialog, DialogClose } from "../../ui/Dialog";
import { useNotify } from "../../ui/Notifications";
import { commandErrorMessage } from "../commandErrorMessage";
import { nameOf } from "../notes/tree";
import { errorOf } from "./useMeeting";
import styles from "./Conversation.module.css";

/** Takes back what an agent did to a note's text (M5-015). Only the user can; agents
 *  have no tool for it. */
export function RestoreNote({
  project,
  change,
}: {
  project: string;
  change: AgentChange;
}) {
  const notify = useNotify();
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const name = nameOf(change.subject);

  const restore = () => {
    setBusy(true);
    setProblem(null);
    restoreNote(project, change.id)
      .then(
        () => {
          setOpen(false);
          notify({
            tone: "success",
            title: "Note restored",
            description: `“${name}” has its text from before this change.`,
          });
        },
        (reason: unknown) => {
          setProblem(
            `The note was not restored. ${commandErrorMessage(errorOf(reason))}`,
          );
        },
      )
      .finally(() => {
        setBusy(false);
      });
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        setProblem(null);
      }}
      trigger={
        <button
          type="button"
          className={styles.restore}
          aria-label={`Restore ${change.subject}`}
        >
          Restore
        </button>
      }
      title={`Restore “${name}”?`}
      description={
        change.what === "noteTrashed"
          ? "The note comes back to its place with the text it had. If there is a note at this place by now, the text of that one goes to this project’s trash, .liurium/trash."
          : "The note gets back the text from before this change, so later changes to it are undone too. The text it has now goes to this project’s trash, .liurium/trash."
      }
      actions={
        <>
          <DialogClose>Cancel</DialogClose>
          <Button variant="primary" disabled={busy} onClick={restore}>
            Restore note
          </Button>
        </>
      }
    >
      {problem !== null && (
        <p role="alert" className={styles.problem}>
          {problem}
        </p>
      )}
    </Dialog>
  );
}
