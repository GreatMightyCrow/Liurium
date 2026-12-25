import { FileText } from "lucide-react";
import { useState } from "react";
import {
  restoreSessionFile,
  type SessionChangedFile,
} from "../../lib/ipc/commands";
import { Button } from "../../ui/Button";
import { Dialog, DialogClose } from "../../ui/Dialog";
import { useNotify } from "../../ui/Notifications";
import { commandErrorMessage } from "../commandErrorMessage";
import { errorOf } from "./useMeeting";
import { Visible } from "./Visible";
import styles from "./AgentPanel.module.css";

/** The files the open session changed, each with "Restore" (M5-019). */
export function ChangedFiles({
  session,
  files,
  onRestored,
}: {
  session: number;
  files: readonly SessionChangedFile[];
  onRestored: () => void;
}) {
  return (
    <>
      <ul className={styles.changed}>
        {files.map((file) => (
          <li key={file.key} className={styles.changedFile}>
            <span className={styles.changedName}>
              <FileText
                className={styles.changedIcon}
                strokeWidth={1.5}
                aria-hidden
              />
              <span className={styles.changedText}>
                <bdi className={styles.changedPath}>
                  <Visible text={file.target} path />
                </bdi>
                <span className={styles.small}>
                  {file.created ? "Created" : "Changed"}
                  {!file.restorable && ", cannot be restored"}
                </span>
              </span>
            </span>
            {file.restorable && (
              <Restore session={session} file={file} onRestored={onRestored} />
            )}
          </li>
        ))}
      </ul>
      <p className={styles.hint}>
        Restore puts back what a file said before this session. What it says now
        goes to the project’s trash.
      </p>
    </>
  );
}

function Restore({
  session,
  file,
  onRestored,
}: {
  session: number;
  file: SessionChangedFile;
  onRestored: () => void;
}) {
  const notify = useNotify();
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const restore = () => {
    setBusy(true);
    setProblem(null);
    restoreSessionFile(session, file.key)
      .then(
        (path) => {
          setOpen(false);
          onRestored();
          notify({
            tone: "success",
            title: file.created ? "File put in the trash" : "File restored",
            description: file.created
              ? `${path} is in the project’s trash.`
              : `${path} has its text from before this session.`,
          });
        },
        (reason: unknown) => {
          setProblem(
            `The file was not restored. ${commandErrorMessage(errorOf(reason))}`,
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
        <Button size="sm" aria-label={`Restore ${file.target}`}>
          Restore
        </Button>
      }
      title="Restore this file?"
      description={
        file.created
          ? "This session created the file. Restoring puts it in the project’s trash, so it is gone from its place."
          : "The file gets back what it said before this session’s first change, so later changes to it are undone too. What it says now goes to the project’s trash."
      }
      actions={
        <>
          <DialogClose>Cancel</DialogClose>
          <Button variant="primary" disabled={busy} onClick={restore}>
            {file.created ? "Put in the trash" : "Restore file"}
          </Button>
        </>
      }
    >
      <p className={styles.dialogPath}>
        <bdi>
          <Visible text={file.target} path />
        </bdi>
      </p>
      {problem !== null && (
        <p role="alert" className={styles.problem}>
          {problem}
        </p>
      )}
    </Dialog>
  );
}
