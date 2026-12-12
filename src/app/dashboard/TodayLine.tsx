import { today } from "../tasks/board";
import { loadBoard } from "./boardView";
import styles from "./Dashboard.module.css";
import { dayCounts } from "./DueTasks";
import { useWidgetData } from "./widget";

const longDate = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  day: "numeric",
  month: "long",
});

function tasks(count: number): string {
  return count === 1 ? "1 task" : `${String(count)} tasks`;
}

// Today's date above the widgets, and one line on what is due in the open project
// (draft 4c, M4-006). The overdue count stands out by weight and color, and says
// "overdue" in words. While loading or after a failure only the date shows: the
// Due tasks widget below says what went wrong.
export function TodayLine() {
  const { data } = useWidgetData(loadBoard);
  const day = today();
  const [year, month, date] = day.split("-").map(Number);
  let summary = null;
  if (data.status === "ready") {
    const view = data.value;
    if (view.state === "noProject") {
      summary = <>No project is open</>;
    } else {
      const { dueToday, overdue } = dayCounts(view.board, day);
      const late = (
        <strong className={styles.late}>
          {dueToday > 0
            ? `${String(overdue)} overdue`
            : `${tasks(overdue)} overdue`}
        </strong>
      );
      summary =
        dueToday === 0 && overdue === 0 ? (
          <>Nothing is due today in {view.project}</>
        ) : overdue === 0 ? (
          <>
            {tasks(dueToday)} due today in {view.project}
          </>
        ) : dueToday === 0 ? (
          <>
            {late} in {view.project}
          </>
        ) : (
          <>
            {tasks(dueToday)} due today and {late} in {view.project}
          </>
        );
    }
  }
  return (
    <div className={styles.today}>
      <p className={styles.date}>
        <time dateTime={day}>
          {longDate.format(new Date(year, month - 1, date))}
        </time>
      </p>
      {summary !== null && <p className={styles.summary}>{summary}</p>}
    </div>
  );
}
