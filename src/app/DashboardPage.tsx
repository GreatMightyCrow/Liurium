import { useCallback, useState } from "react";
import { PageHeader } from "../ui/PageHeader";
import styles from "./dashboard/Dashboard.module.css";
import { SearchField } from "./dashboard/SearchField";
import { TodayLine } from "./dashboard/TodayLine";
import {
  DashboardChanges,
  DashboardRefresh,
  type WidgetDefinition,
} from "./dashboard/widget";
import { WidgetFrame } from "./dashboard/WidgetFrame";
import { dashboardWidgets } from "./dashboard/widgets";
import { useNoteChanges } from "./notes/useNoteChanges";

interface DashboardPageProps {
  /** Defaults to the app's widgets; tests pass their own. */
  widgets?: readonly WidgetDefinition[];
  /** The date and the line on what is due; tests of single widgets leave it out,
   *  as it loads the board too. */
  dayLine?: boolean;
}

// The start page (M4-005, look from draft 4c in M4-006): the search field in the
// header, today's date and what is due, then the widgets in a grid that follows
// the window's width. One wait for outside changes serves every widget.
export function DashboardPage({
  widgets = dashboardWidgets,
  dayLine = true,
}: DashboardPageProps) {
  const [changes, setChanges] = useState(0);
  const refresh = useCallback(() => {
    setChanges((last) => last + 1);
  }, []);
  useNoteChanges(refresh);
  return (
    <>
      <PageHeader title="Dashboard" actions={<SearchField />} />
      <DashboardRefresh.Provider value={refresh}>
        <DashboardChanges.Provider value={changes}>
          <div className={styles.page}>
            {dayLine && <TodayLine />}
            <div className={styles.grid}>
              {widgets.map((widget) => (
                <WidgetFrame key={widget.id} widget={widget} />
              ))}
            </div>
          </div>
        </DashboardChanges.Provider>
      </DashboardRefresh.Provider>
    </>
  );
}
