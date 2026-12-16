import {
  FileText,
  Folder,
  LayoutDashboard,
  ListChecks,
  MessagesSquare,
  Search,
  Settings,
  Waypoints,
  type LucideIcon,
} from "lucide-react";

export interface Area {
  path: string;
  label: string;
  icon: LucideIcon;
  /** What the page will hold; shown until the area is built. */
  summary: string;
  /** "end" areas sit at the bottom of the sidebar. */
  placement: "main" | "end";
  /** The area has pages below its path, such as `/notes/Ideas/Plan.md`. */
  nested?: true;
}

// The app's main areas (ADR-0014). Paths are defined here only; the sidebar and
// the routes both read them from this list.
export const areas: readonly Area[] = [
  {
    path: "/",
    label: "Dashboard",
    icon: LayoutDashboard,
    summary:
      "This page will show widgets for your projects, tasks, and recent notes.",
    placement: "main",
  },
  {
    path: "/projects",
    label: "Projects",
    icon: Folder,
    summary:
      "This page will list your projects and let you create and open them.",
    placement: "main",
  },
  {
    path: "/notes",
    label: "Notes",
    icon: FileText,
    summary: "This page will show the Markdown notes of the open project.",
    placement: "main",
    nested: true,
  },
  {
    path: "/tasks",
    label: "Tasks",
    icon: ListChecks,
    summary: "This page will show the Kanban board of the open project.",
    placement: "main",
  },
  {
    path: "/graph",
    label: "Graph",
    icon: Waypoints,
    summary: "How the open project's notes, tags and tasks link.",
    placement: "main",
  },
  {
    path: "/agents",
    label: "Agents",
    icon: MessagesSquare,
    summary: "Which agents work with the open project, and how they connect.",
    placement: "main",
  },
  {
    path: "/search",
    label: "Search",
    icon: Search,
    summary: "Search the open project's notes and every project by name.",
    placement: "main",
  },
  {
    path: "/settings",
    label: "Settings",
    icon: Settings,
    summary: "This page will hold the application settings.",
    placement: "end",
  },
];
