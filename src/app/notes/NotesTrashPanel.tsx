import { FileText, Folder, Link2, RotateCcw, Trash2, X } from "lucide-react";
import {
  type RefObject,
  type SubmitEvent,
  useEffect,
  useId,
  useRef,
  useState,
} from "react";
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
import { Tooltip } from "../../ui/Tooltip";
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

function placeName(item: TrashedNote): string {
  return item.folderPath === null || item.folderPath === ""
    ? "the top of the project"
    : item.folderPath;
}

/** Tells items of one name apart when one is about to go for good. */
function fromPlace(item: TrashedNote): string {
  return item.folderPath === null || item.folderPath === ""
    ? ""
    : `From ${item.folderPath}. `;
}

/** Where an item was and when it was deleted, for its tooltip and screen readers. */
function aboutItem(item: TrashedNote): string {
  const place =
    item.folderPath === null
      ? "place unknown"
      : item.folderPath === ""
        ? "from the top of the project"
        : `from ${item.folderPath}`;
  const time =
    item.deleted === null
      ? "time unknown"
      : `deleted ${fullTime.format(new Date(item.deleted))}`;
  const link = item.link
    ? ". A link to another place, it can only be deleted"
    : "";
  return `${place}, ${time}${link}`;
}

/** The items under the day they were deleted, in the order they come. */
function byDay(
  listed: readonly TrashedNote[],
  now: Date,
): [string, TrashedNote[]][] {
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  const days = new Map<string, TrashedNote[]>(
    ["Today", "Yesterday", "Older", "Time unknown"].map((day) => [day, []]),
  );
  for (const item of listed) {
    const deleted = item.deleted === null ? null : new Date(item.deleted);
    const day =
      deleted === null
        ? "Time unknown"
        : deleted >= today
          ? "Today"
          : deleted >= yesterday
            ? "Yesterday"
            : "Older";
    days.get(day)?.push(item);
  }
  return [...days].filter(([, members]) => members.length > 0);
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
  const panel = useRef<HTMLElement>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  /** Where focus goes when a dialog closes: the button that asked, or the heading
   *  when that button goes away with its row. */
  const returnTo = useRef<HTMLElement | null>(null);
  const [asking, setAsking] = useState<Asking | null>(null);
  const [busy, setBusy] = useState(false);
  /** The outcome of the last action, said once. */
  const [said, setSaid] = useState<{ text: string; problem: boolean } | null>(
    null,
  );

  useEffect(() => {
    heading.current?.focus();
  }, []);

  const rememberButton = () => {
    const focused = document.activeElement;
    returnTo.current = focused instanceof HTMLElement ? focused : null;
  };
  const ask = (next: Asking) => {
    rememberButton();
    setAsking(next);
  };

  // The button that was used is gone or was switched off, which loses the focus. It
  // stays in the panel, unless the user has gone elsewhere meanwhile.
  const keepFocus = () => {
    const focused = document.activeElement;
    if (
      focused === null ||
      focused === document.body ||
      panel.current?.contains(focused) === true
    ) {
      heading.current?.focus();
    }
  };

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
          keepFocus();
        }
        onChanged();
      },
      (reason: unknown) => {
        setBusy(false);
        setSaid({
          text: `${failed} ${commandErrorMessage(errorOf(reason))}`,
          problem: true,
        });
        keepFocus();
        onChanged();
      },
    );
  };

  const restore = (item: TrashedNote) => {
    rememberButton();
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
    returnTo.current = heading.current;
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
              : `${items(removed)} deleted. ${items(left)} could not be deleted; ${left === 1 ? "it" : "they"} may be write-protected or open in another program.`,
          ),
        "The trash was not emptied.",
      );
    }
  };

  const readOnlyList =
    state.status === "ready" && state.trash.readOnly && state.trash.total > 0;
  const emptiable =
    state.status === "ready" && !state.trash.readOnly ? state.trash.total : 0;

  return (
    <section
      ref={panel}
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
      {/* Without buttons in it, the list itself takes focus, so keys can scroll it. */}
      <div className={styles.body} tabIndex={readOnlyList ? 0 : undefined}>
        <Body
          state={state}
          busy={busy}
          now={new Date()}
          onRestore={restore}
          onDelete={(item) => {
            ask({ kind: "delete", item });
          }}
        />
      </div>
      {(said !== null || emptiable > 0) && (
        <footer className={styles.footer}>
          {said !== null && (
            <p
              className={said.problem ? styles.problem : styles.quiet}
              role={said.problem ? "alert" : "status"}
            >
              {said.text}
            </p>
          )}
          {emptiable > 0 && (
            <Button
              size="sm"
              variant="ghost"
              disabled={busy}
              onClick={() => {
                ask({ kind: "empty", total: emptiable });
              }}
            >
              Empty trash…
            </Button>
          )}
        </footer>
      )}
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
                  ? `${fromPlace(asking.item)}The folder and everything in it cannot be restored afterwards.`
                  : `${fromPlace(asking.item)}It cannot be restored afterwards.`
              : asking.total === 1
                ? "The one item in the trash is deleted for good. It cannot be restored afterwards."
                : `All ${items(asking.total)} in the trash are deleted for good. They cannot be restored afterwards.`
          }
          finalFocus={returnTo}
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
          finalFocus={returnTo}
          onClose={() => {
            setAsking(null);
          }}
          onRestored={(path) => {
            returnTo.current = heading.current;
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
}: {
  state: TrashState;
  busy: boolean;
  now: Date;
  onRestore: (item: TrashedNote) => void;
  onDelete: (item: TrashedNote) => void;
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
      {total === 0 && (
        <p className={styles.quiet}>
          The trash is empty. Deleted notes and folders wait here until you
          restore them or delete them for good.
        </p>
      )}
      {byDay(listed, now).map(([day, members]) => (
        <section key={day}>
          <h3 className={styles.day}>{day}</h3>
          <ul className={styles.list}>
            {members.map((item) => (
              <Row
                key={item.id}
                item={item}
                actions={!readOnly}
                busy={busy}
                onRestore={onRestore}
                onDelete={onDelete}
              />
            ))}
          </ul>
        </section>
      ))}
      {total > listed.length && (
        <p className={styles.quiet}>
          {`Not shown: ${count.format(total - listed.length)} older. Restore or delete newer items to see more.`}
        </p>
      )}
    </>
  );
}

// One line per item (owner, 2026-12-18): the old place and the time show when pointing
// at the name, and are read out with it.
function Row({
  item,
  actions,
  busy,
  onRestore,
  onDelete,
}: {
  item: TrashedNote;
  actions: boolean;
  busy: boolean;
  onRestore: (item: TrashedNote) => void;
  onDelete: (item: TrashedNote) => void;
}) {
  const Icon = item.link ? Link2 : item.folder ? Folder : FileText;
  const about = aboutItem(item);
  return (
    <li className={styles.row}>
      <Tooltip label={`${item.name}, ${about}`}>
        <span className={styles.name}>
          <Icon className={styles.mark} strokeWidth={1.5} aria-hidden />
          <span className={styles.nameText}>{item.name}</span>
          <span className={styles.readOut}>{`, ${about}`}</span>
        </span>
      </Tooltip>
      {actions && (
        <span className={styles.actions}>
          {item.restorable && (
            <IconButton
              icon={RotateCcw}
              label={`Restore to ${placeName(item)}`}
              size="sm"
              disabled={busy}
              onClick={() => {
                onRestore(item);
              }}
            />
          )}
          <IconButton
            icon={Trash2}
            label="Delete for good…"
            size="sm"
            disabled={busy}
            onClick={() => {
              onDelete(item);
            }}
          />
        </span>
      )}
    </li>
  );
}

function RestoreAs({
  asking,
  finalFocus,
  onClose,
  onRestored,
}: {
  asking: Extract<Asking, { kind: "rename" }>;
  finalFocus: RefObject<HTMLElement | null>;
  onClose: () => void;
  onRestored: (path: string) => void;
}) {
  const formId = useId();
  const [name, setName] = useState(asking.proposal);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | undefined>(undefined);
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
      title={`“${asking.taken}” already exists`}
      finalFocus={finalFocus}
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
          label="Restore as"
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
