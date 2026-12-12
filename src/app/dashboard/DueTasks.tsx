import { Circle, CircleDot } from "lucide-react";
import { Link, useLocation } from "wouter";
import type { Board, BoardColumn, Task } from "../../lib/ipc/commands";
import { dueLabel, PRIORITY_LABEL, today } from "../tasks/board";
import { requestTask } from "../tasks/taskRequest";
import { loadBoard } from "./boardView";
import styles from "./Dashboard.module.css";
import { NoProject, useWidgetData, WidgetContent } from "./widget";

/** The widget lists at most this many tasks. */
export const DUE_TASKS = 8;
/** Days after today that still count as coming up. */
export const DUE_DAYS = 7;

export interface DueTask {
  task: Task;
  column: string;
  /** The task's column is the board's first: not started yet. */
  first: boolean;
}

const RANK = { high: 0, medium: 1, low: 2, none: 3 } as const;

/** `day` plus `days`, in the form dates are stored. */
export function addDays(day: string, days: number): string {
  const [year, month, date] = day.split("-").map(Number);
  return today(new Date(year, month - 1, date + days));
}

/** Whole days from `from` to `to`, both in the form dates are stored. */
export function daysBetween(from: string, to: string): number {
  const at = (day: string) => {
    const [year, month, date] = day.split("-").map(Number);
    return Date.UTC(year, month - 1, date);
  };
  return Math.round((at(to) - at(from)) / 86_400_000);
}

/** The columns whose tasks are not finished. The last column holds finished tasks
 *  (owner decision), so it never counts; a board with one column has nothing
 *  finished. */
function openColumns(board: Board): BoardColumn[] {
  return board.columns.length > 1 ? board.columns.slice(0, -1) : board.columns;
}

/** Tasks due by `day` plus `DUE_DAYS`, overdue first, then by date and priority. */
export function dueTasks(
  board: Board,
  day: string,
  count = DUE_TASKS,
): { shown: DueTask[]; more: number } {
  const until = addDays(day, DUE_DAYS);
  const first = board.columns.length > 0 ? board.columns[0].id : undefined;
  const due = openColumns(board)
    .flatMap((column) =>
      column.tasks.map((task) => ({
        task,
        column: column.name,
        first: column.id === first,
      })),
    )
    .filter(({ task }) => task.due !== null && task.due <= until)
    .sort(
      (a, b) =>
        (a.task.due ?? "").localeCompare(b.task.due ?? "") ||
        RANK[a.task.priority] - RANK[b.task.priority],
    );
  return { shown: due.slice(0, count), more: Math.max(0, due.length - count) };
}

/** How many open tasks are due on `day`, and how many before it. */
export function dayCounts(
  board: Board,
  day: string,
): { dueToday: number; overdue: number } {
  let dueToday = 0;
  let overdue = 0;
  for (const column of openColumns(board)) {
    for (const task of column.tasks) {
      if (task.due === day) {
        dueToday += 1;
      } else if (task.due !== null && task.due < day) {
        overdue += 1;
      }
    }
  }
  return { dueToday, overdue };
}

/** What the Due cell says: how late, "Today", or the date. */
export function whenDue(due: string, day: string): string {
  if (due < day) {
    const late = daysBetween(due, day);
    return late === 1 ? "1 day overdue" : `${String(late)} days overdue`;
  }
  return due === day ? "Today" : dueLabel(due);
}

// The open project's tasks that are overdue or due within a week, as a table. A
// click on a task opens it in the board's side panel.
export function DueTasks() {
  const { data, reload } = useWidgetData(loadBoard);
  const [, navigate] = useLocation();
  const day = today();
  return (
    <WidgetContent
      data={data}
      loading="Loading tasks…"
      failed="Tasks could not be loaded."
      onRetry={reload}
    >
      {(view) => {
        if (view.state === "noProject") {
          return (
            <NoProject text="No project is open. Open one to see its tasks here." />
          );
        }
        const { shown, more } = dueTasks(view.board, day);
        if (shown.length === 0) {
          return (
            <p className={styles.note}>
              Nothing is due in the next {DUE_DAYS} days.
            </p>
          );
        }
        return (
          <div className={styles.stack}>
            <table className={styles.table}>
              <thead>
                <tr>
                  <th scope="col">Task</th>
                  <th scope="col">Due</th>
                  <th scope="col">Priority</th>
                  <th scope="col">Column</th>
                </tr>
              </thead>
              <tbody>
                {shown.map(({ task, column, first }) => {
                  const due = task.due ?? day;
                  const when =
                    due < day ? "overdue" : due === day ? "today" : undefined;
                  const Icon = first ? Circle : CircleDot;
                  return (
                    <tr key={task.id} data-due={when}>
                      <td>
                        <button
                          type="button"
                          className={styles.task}
                          onClick={() => {
                            requestTask(task.id);
                            navigate("/tasks");
                          }}
                        >
                          <Icon
                            className={styles.icon}
                            data-started={first ? undefined : ""}
                            strokeWidth={1.5}
                            aria-hidden
                          />
                          <span className={styles.name}>{task.title}</span>
                        </button>
                      </td>
                      <td>{whenDue(due, day)}</td>
                      <td>{PRIORITY_LABEL[task.priority]}</td>
                      <td className={styles.quiet}>{column}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
            {more > 0 && (
              <Link href="/tasks" className={styles.more}>
                And {more} more on the board
              </Link>
            )}
          </div>
        );
      }}
    </WidgetContent>
  );
}
