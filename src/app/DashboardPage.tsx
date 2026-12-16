import { useCallback, useState } from "react";
import { waitAgentTasks } from "../lib/ipc/commands";
import { PageHeader } from "../ui/PageHeader";
import { CustomizeDialog } from "./dashboard/CustomizeDialog";
import styles from "./dashboard/Dashboard.module.css";
import { SearchField } from "./dashboard/SearchField";
import { TodayLine } from "./dashboard/TodayLine";
import { useLayout } from "./dashboard/useLayout";
import {
  DashboardChanges,
  DashboardRefresh,
  type WidgetDefinition,
} from "./dashboard/widget";
import { WidgetFrame } from "./dashboard/WidgetFrame";
import { dashboardWidgets } from "./dashboard/widgets";
import { useNoteChanges } from "./notes/useNoteChanges";
import { useWaitFor } from "./useWaitFor";

// The start page (M4-005, look from draft 4c in M4-006): the search field and
// Customize in the header, today's date and what is due, then the widgets the user
// chose, in their order (M4-007). The arrangement loads first, so a hidden widget
// never shows for a moment.
export function DashboardPage() {
  const { state, change } = useLayout(dashboardWidgets);
  return (
    <>
      <PageHeader
        title="Dashboard"
        actions={
          <>
            <CustomizeDialog
              widgets={dashboardWidgets}
              state={state}
              onChange={change}
            />
            <SearchField />
          </>
        }
      />
      <DashboardBody
        widgets={
          state.status === "ready"
            ? state.arranged
                .filter((each) => each.shown)
                .map((each) => each.widget)
            : null
        }
      />
    </>
  );
}

interface DashboardBodyProps {
  /** The widgets to show, in order; `null` while the arrangement loads. */
  widgets: readonly WidgetDefinition[] | null;
  /** The date and the line on what is due; tests of single widgets leave it out,
   *  as it loads the board too. */
  dayLine?: boolean;
}

// The page below the header: the day line and the widgets in a grid that follows the
// window's width. One wait for outside changes to notes and one for agents' changes to
// tasks serve every widget. Tests of single widgets render this directly.
export function DashboardBody({ widgets, dayLine = true }: DashboardBodyProps) {
  const [changes, setChanges] = useState(0);
  const refresh = useCallback(() => {
    setChanges((last) => last + 1);
  }, []);
  useNoteChanges(refresh);
  useWaitFor(waitAgentTasks, refresh);
  return (
    <DashboardRefresh.Provider value={refresh}>
      <DashboardChanges.Provider value={changes}>
        <div className={styles.page}>
          {dayLine && <TodayLine />}
          {widgets !== null && widgets.length === 0 && (
            <p className={styles.note}>
              Every section is hidden. Customize brings them back.
            </p>
          )}
          {widgets !== null && widgets.length > 0 && (
            <div className={styles.grid}>
              {widgets.map((widget) => (
                <WidgetFrame key={widget.id} widget={widget} />
              ))}
            </div>
          )}
        </div>
      </DashboardChanges.Provider>
    </DashboardRefresh.Provider>
  );
}
