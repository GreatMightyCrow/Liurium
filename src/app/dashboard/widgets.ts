import { CalendarDays, Folder, History, ListChecks } from "lucide-react";
import { DueTasks } from "./DueTasks";
import { RecentNotes } from "./RecentNotes";
import { RecentProjects } from "./RecentProjects";
import { TasksOverview } from "./TasksOverview";
import type { WidgetDefinition } from "./widget";

// The dashboard's widgets, in the order they show below the day line (set chosen by
// the owner in M4-006, look and order from draft 4c). The search field sits in the
// page header. Choosing and ordering them is M4-007.
export const dashboardWidgets: readonly WidgetDefinition[] = [
  {
    id: "recentNotes",
    title: "Recently edited",
    icon: History,
    size: "wide",
    Body: RecentNotes,
  },
  {
    id: "dueTasks",
    title: "Overdue, today and the next 7 days",
    icon: CalendarDays,
    size: "wide",
    Body: DueTasks,
  },
  {
    id: "tasksOverview",
    title: "Board",
    icon: ListChecks,
    size: "normal",
    Body: TasksOverview,
  },
  {
    id: "recentProjects",
    title: "Projects",
    icon: Folder,
    size: "normal",
    Body: RecentProjects,
  },
];
