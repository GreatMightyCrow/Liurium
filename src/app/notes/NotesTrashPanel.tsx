import { FileText, Folder, Link2, RotateCcw, X } from "lucide-react";
import { type SubmitEvent, useEffect, useId, useRef, useState } from "react";
import {
  deleteTrashedNote,
  emptyNotesTrash,
  notesTrash,
  restoreTrashedNote,
} from "../../lib/ipc/commands";
import type { NotesTrash } from "../../lib/ipc/bindings/NotesTrash";
import type { TrashedNote } from "../../lib/ipc/bindings/TrashedNote";
import { type CommandError, CommandFailure } from "../../lib/ipc/errors";
import { Button } from "../../ui/Button";
import { Dialog, DialogClose } from "../../ui/Dialog";
import { IconButton } from "../../ui/IconButton";
import { TextField } from "../../ui/TextField";
import { ago } from "../ago";
import { commandErrorMessage } from "../commandErrorMessage";
import styles from "./NotesTrashPanel.module.css";

export type TrashState =
  | { status: "loading" }
  | { status: "ready"; trash: NotesTrash }
  | { status: "failed"; error: CommandError };

function errorOf(reason: unknown): CommandError {
  return reason instanceof CommandFailure ? reason.error : { kind: "internal" };
}

/** The notes' trash, read again whenever `version` changes (M5-018). The last list
 *  stays while a new one loads, so the count does not flicker. */
export function useNotesTrash(version: number): TrashState {
  const [state, setState] = useState<TrashState>({ status: "loading" });
  useEffect(() => {
    let current = true;
    notesTrash().then(
      (trash) => {
        if (current) {
          setState({ status: "ready", trash });
        }
      },
      (reason: unknown) => {
        if (current) {
          setState({ status: "failed", error: errorOf(reason) });
        }
      },
    );
    return () => {
      current = false;
    };
  }, [version]);
  return state;
}

const count = new Intl.NumberFormat("en");
const fullTime = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

function items(n: number): string {
  return `${count.format(n)} ${n === 1 ? "item" : "items"}`;
}

function placeOf(item: TrashedNote): string {
  if (item.folderPath === null) {
    return "Place unknown";
  }
  return item.folderPath === ""
    ? "Top of the project"
    : `In ${item.folderPath}`;
}

type Asking =
  | { kind: "delete"; item: TrashedNote }
  | { kind: "empty"; total: number }
  | { kind: "rename"; item: TrashedNote; taken: string; proposal: string };

interface NotesTrashPanelProps {
  state: TrashState;
  /** After anything changed: the notes and the trash are read again. */
  onChanged: () => void;
  onClose: () => void;
}

// The trash beside the open note: what was deleted, from where and when; put back,
// delete for good, or empty it all, each deletion after a question (M5-018).
export function NotesTrashPanel({
  state,
  onChanged,
  onClose,
}: NotesTrashPanelProps) {
  const heading = useRef<HTMLHeadingElement>(null);
  const [asking, setAsking] = useState<Asking | null>(null);
  const [busy, setBusy] = useState(false);
  /** The outcome of the last action, said once. */
  const [said, setSaid] = useState<{ text: string; problem: boolean } | null>(
    null,
  );

  useEffect(() => {
    heading.current?.focus();
  }, []);

  const act = (
    action: () => Promise<string | null>,
    failed: string,
  ): Promise<void> => {
    setBusy(true);
    setSaid(null);
    return action().then(
      (text) => {
        setBusy(false);
        if (text !== null) {
          setSaid({ text, problem: false });
        }
        onChanged();
      },
      (reason: unknown) => {
        setBusy(false);
        setSaid({
          text: `${failed} ${commandErrorMessage(errorOf(reason))}`,
          problem: true,
        });
        onChanged();
      },
    );
  };

  const restore = (item: TrashedNote) => {
    void act(async () => {
      const outcome = await restoreTrashedNote(item.id);
      if (outcome.state === "taken") {
        setAsking({
          kind: "rename",
          item,
          taken: outcome.name,
          proposal: outcome.proposal,
        });
        return null;
      }
      return `“${item.name}” is back.`;
    }, `“${item.name}” was not restored.`);
  };

  const confirm = () => {
    if (asking === null || asking.kind === "rename") {
      return;
    }
    setAsking(null);
    if (asking.kind === "delete") {
      const { item } = asking;
      void act(
        () => deleteTrashedNote(item.id).then(() => `“${item.name}” is gone.`),
        `“${item.name}” was not deleted.`,
      );
    } else {
      void act(
        () =>
          emptyNotesTrash().then(({ removed, left }) =>
            left === 0
              ? `${items(removed)} deleted.`
              : `${items(removed)} deleted. ${items(left)} could not be deleted; they may be write-protected or open in another program.`,
          ),
        "The trash was not emptied.",
      );
    }
  };

  return (
    <section
      className={styles.panel}
      aria-label="Trash"
      onKeyDown={(event) => {
        if (event.key === "Escape" && asking === null) {
          onClose();
        }
      }}
    >
      <header className={styles.header}>
        <h2 ref={heading} className={styles.heading} tabIndex={-1}>
          Trash
        </h2>
        <IconButton icon={X} label="Close trash" size="sm" onClick={onClose} />
      </header>
      <div className={styles.body}>
        <Body
          state={state}
          busy={busy}
          now={new Date()}
          onRestore={restore}
          onDelete={(item) => {
            setAsking({ kind: "delete", item });
          }}
          onEmpty={(total) => {
            setAsking({ kind: "empty", total });
          }}
        />
        {said !== null && (
          <p
            className={said.problem ? styles.problem : styles.said}
            role={said.problem ? "alert" : "status"}
          >
            {said.text}
          </p>
        )}
      </div>
      {asking !== null && asking.kind !== "rename" && (
        <Dialog
          open
          title={
            asking.kind === "delete"
              ? `Delete “${asking.item.name}” for good?`
              : "Empty the trash?"
          }
          description={
            asking.kind === "delete"
              ? asking.item.link
                ? "The link is removed; what it points to stays. This cannot be undone."
                : asking.item.folder
                  ? "The folder and everything in it cannot be restored afterwards."
                  : "It cannot be restored afterwards."
              : `All ${items(asking.total)} in the trash are deleted for good. They cannot be restored afterwards.`
          }
          onOpenChange={(open) => {
            if (!open) {
              setAsking(null);
            }
          }}
          actions={
            <>
              <DialogClose>Keep</DialogClose>
              <Button variant="danger" onClick={confirm}>
                {asking.kind === "delete" ? "Delete for good" : "Empty trash"}
              </Button>
            </>
          }
        />
      )}
      {asking?.kind === "rename" && (
        <RestoreAs
          asking={asking}
          onClose={() => {
            setAsking(null);
          }}
          onRestored={(path) => {
            setAsking(null);
            setSaid({
              text: `“${asking.item.name}” is back as ${path}.`,
              problem: false,
            });
            onChanged();
          }}
        />
      )}
    </section>
  );
}

function Body({
  state,
  busy,
  now,
  onRestore,
  onDelete,
  onEmpty,
}: {
  state: TrashState;
  busy: boolean;
  now: Date;
  onRestore: (item: TrashedNote) => void;
  onDelete: (item: TrashedNote) => void;
  onEmpty: (total: number) => void;
}) {
  if (state.status === "loading") {
    return <p className={styles.quiet}>Looking into the trash…</p>;
  }
  if (state.status === "failed") {
    return (
      <p className={styles.problem} role="alert">
        {`The trash could not be read. ${commandErrorMessage(state.error)}`}
      </p>
    );
  }
  const { items: listed, total, readOnly } = state.trash;
  return (
    <>
      {readOnly && (
        <p className={styles.quiet}>
          This project is write-protected. The trash can be seen but not
          changed.
        </p>
      )}
      {total === 0 ? (
        <p className={styles.quiet}>
          The trash is empty. Deleted notes and folders wait here until you
          restore them or delete them for good.
        </p>
      ) : (
        <>
          {!readOnly && (
            <div>
              <Button
                size="sm"
                variant="ghost"
                disabled={busy}
                onClick={() => {
                  onEmpty(total);
                }}
              >
                Empty trash…
              </Button>
            </div>
          )}
          <ul className={styles.list}>
            {listed.map((item) => (
              <Row
                key={item.id}
                item={item}
                now={now}
                actions={!readOnly}
                busy={busy}
                onRestore={onRestore}
                onDelete={onDelete}
              />
            ))}
          </ul>
          {total > listed.length && (
            <p className={styles.quiet}>
              {`And ${items(total - listed.length)} more, older ones. They show here when newer ones are gone.`}
            </p>
          )}
        </>
      )}
    </>
  );
}

function Row({
  item,
  now,
  actions,
  busy,
  onRestore,
  onDelete,
}: {
  item: TrashedNote;
  now: Date;
  actions: boolean;
  busy: boolean;
  onRestore: (item: TrashedNote) => void;
  onDelete: (item: TrashedNote) => void;
}) {
  const Icon = item.link ? Link2 : item.folder ? Folder : FileText;
  const deleted = item.deleted === null ? null : new Date(item.deleted);
  return (
    <li className={styles.row}>
      <span className={styles.name}>
        <Icon className={styles.mark} strokeWidth={1.5} aria-hidden />
        {item.name}
      </span>
      <span className={styles.meta}>
        {placeOf(item)}
        {", "}
        {deleted === null ? (
          "time unknown"
        ) : (
          <time
            dateTime={item.deleted ?? undefined}
            title={fullTime.format(deleted)}
          >
            {ago(deleted, now)}
          </time>
        )}
      </span>
      {item.link && (
        <span className={styles.meta}>
          A link to another place. It can only be deleted.
        </span>
      )}
      {actions && (
        <span className={styles.actions}>
          {item.restorable && (
            <Button
              size="sm"
              variant="ghost"
              disabled={busy}
              onClick={() => {
                onRestore(item);
              }}
            >
              <RotateCcw
                className={styles.mark}
                strokeWidth={1.5}
                aria-hidden
              />
              Restore
            </Button>
          )}
          <Button
            size="sm"
            variant="ghost"
            disabled={busy}
            onClick={() => {
              onDelete(item);
            }}
          >
            Delete for good…
          </Button>
        </span>
      )}
    </li>
  );
}

function RestoreAs({
  asking,
  onClose,
  onRestored,
}: {
  asking: Extract<Asking, { kind: "rename" }>;
  onClose: () => void;
  onRestored: (path: string) => void;
}) {
  const formId = useId();
  const [name, setName] = useState(asking.proposal);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | undefined>(undefined);
  const where =
    asking.item.folderPath === null || asking.item.folderPath === ""
      ? "at the top of the project"
      : `in ${asking.item.folderPath}`;

  const submit = (event: SubmitEvent<HTMLFormElement>) => {
    event.preventDefault();
    setBusy(true);
    setError(undefined);
    restoreTrashedNote(asking.item.id, name).then(
      (outcome) => {
        setBusy(false);
        if (outcome.state === "restored") {
          onRestored(outcome.path);
        } else {
          setError(
            `“${outcome.name}” exists too. Liurium proposes “${outcome.proposal}”.`,
          );
          setName(outcome.proposal);
        }
      },
      (reason: unknown) => {
        setBusy(false);
        setError(commandErrorMessage(errorOf(reason)));
      },
    );
  };

  return (
    <Dialog
      open
      title={`Restore “${asking.item.name}”`}
      description={`“${asking.taken}” already exists ${where}. Nothing is replaced: restore it under another name.`}
      onOpenChange={(open) => {
        if (!open) {
          onClose();
        }
      }}
      actions={
        <>
          <DialogClose>Cancel</DialogClose>
          <Button
            type="submit"
            form={formId}
            variant="primary"
            disabled={busy || name.trim() === ""}
          >
            Restore
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit}>
        <TextField
          label="Name"
          value={name}
          error={error}
          autoFocus
          onChange={(event) => {
            setName(event.target.value);
          }}
        />
      </form>
    </Dialog>
  );
}
