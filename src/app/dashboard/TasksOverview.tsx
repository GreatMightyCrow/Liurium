import { Link } from "wouter";
import { countTasks } from "../tasks/filter";
import { loadBoard } from "./boardView";
import styles from "./Dashboard.module.css";
import { NoProject, useWidgetData, WidgetContent } from "./widget";

/** Where a column stands on the board: the first holds what is not started, the
 *  last what is finished (owner decision), the ones between what is under way. */
function stage(at: number, count: number): "first" | "middle" | "last" {
  if (at === 0) {
    return "first";
  }
  return at === count - 1 ? "last" : "middle";
}

// How many tasks each column of the open project's board holds: one bar split by
// column, and the numbers as text below it. The bar only draws the numbers the
// text already says, so screen readers skip it. The board is one click away.
export function TasksOverview() {
  const { data, reload } = useWidgetData(loadBoard);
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
        const { columns } = view.board;
        if (countTasks(view.board) === 0) {
          return (
            <div className={styles.empty}>
              <p className={styles.note}>This project has no tasks yet.</p>
              <Link href="/tasks" className={styles.more}>
                Open the board
              </Link>
            </div>
          );
        }
        return (
          <div className={styles.stack}>
            <div className={styles.bar} aria-hidden>
              {columns.map((column, at) =>
                column.tasks.length === 0 ? null : (
                  <span
                    key={column.id}
                    data-stage={stage(at, columns.length)}
                    style={{ flexGrow: column.tasks.length }}
                  />
                ),
              )}
            </div>
            <dl className={styles.counts}>
              {columns.map((column, at) => (
                <div key={column.id} className={styles.count}>
                  {/* The name comes first, as a list of terms needs; the number
                      shows before it. */}
                  <dt className={styles.name}>{column.name}</dt>
                  <dd>
                    <span
                      className={styles.swatch}
                      data-stage={stage(at, columns.length)}
                      aria-hidden
                    />
                    {column.tasks.length}
                  </dd>
                </div>
              ))}
            </dl>
            <Link href="/tasks" className={styles.more}>
              Open the board
            </Link>
          </div>
        );
      }}
    </WidgetContent>
  );
}
