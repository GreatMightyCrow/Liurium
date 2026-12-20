import { CircleX } from "lucide-react";
import { useContext, useState } from "react";
import { Link, useLocation } from "wouter";
import {
  listProjects,
  openProject,
  type ProjectEntry,
} from "../../lib/ipc/commands";
import { type CommandError, CommandFailure } from "../../lib/ipc/errors";
import { Button } from "../../ui/Button";
import { useLeaveProject } from "../agents/leaveProject";
import { commandErrorMessage } from "../commandErrorMessage";
import styles from "./Dashboard.module.css";
import { DashboardRefresh, useWidgetData, WidgetContent } from "./widget";

/** The widget lists at most this many projects. */
export const RECENT_PROJECTS = 3;

function errorOf(reason: unknown): CommandError {
  return reason instanceof CommandFailure ? reason.error : { kind: "internal" };
}

// The projects opened last (Rust lists them that way), the open one marked. A click
// opens another project, and every widget then shows that one. A missing folder
// is found again on the Projects page.
export function RecentProjects() {
  const { data, reload } = useWidgetData(listProjects);
  const refresh = useContext(DashboardRefresh);
  const leave = useLeaveProject();
  const [, navigate] = useLocation();
  const [opening, setOpening] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  const open = (project: ProjectEntry) => {
    setOpening(project.id);
    setProblem(null);
    leave(() => openProject(project.id)).then(
      (info) => {
        setOpening(null);
        if (info === null) {
          return;
        }
        // The sync warning (M2-010) is shown on the Projects page.
        if (info.syncedBy !== null) {
          navigate("/projects");
          return;
        }
        refresh();
      },
      (reason: unknown) => {
        setOpening(null);
        setProblem(
          `“${project.name}” could not be opened. ${commandErrorMessage(errorOf(reason))}`,
        );
        refresh();
      },
    );
  };

  return (
    <WidgetContent
      data={data}
      loading="Loading projects…"
      failed="Projects could not be listed."
      onRetry={reload}
    >
      {(projects) => {
        if (projects.length === 0) {
          return (
            <div className={styles.empty}>
              <p className={styles.note}>No projects yet.</p>
              <Button
                size="sm"
                onClick={() => {
                  navigate("/projects");
                }}
              >
                Go to Projects
              </Button>
            </div>
          );
        }
        return (
          <div className={styles.stack}>
            {problem !== null && (
              <p role="alert" className={styles.note}>
                <CircleX
                  className={[styles.icon, styles.danger].join(" ")}
                  strokeWidth={1.5}
                  aria-hidden
                />
                {problem}
              </p>
            )}
            <ul className={styles.projects}>
              {projects.slice(0, RECENT_PROJECTS).map((project) => (
                <li key={project.id}>
                  <ProjectLine
                    project={project}
                    busy={opening !== null}
                    onOpen={open}
                  />
                </li>
              ))}
            </ul>
            {projects.length > RECENT_PROJECTS && (
              <Link href="/projects" className={styles.more}>
                All {projects.length} projects
              </Link>
            )}
          </div>
        );
      }}
    </WidgetContent>
  );
}

interface ProjectLineProps {
  project: ProjectEntry;
  busy: boolean;
  onOpen: (project: ProjectEntry) => void;
}

function ProjectLine({ project, busy, onOpen }: ProjectLineProps) {
  const folder = (
    <span className={styles.folder} title={project.folder}>
      {project.folder}
    </span>
  );
  if (project.status === "missing") {
    return (
      <Link href="/projects" className={styles.project}>
        <span className={styles.name}>{project.name}</span>
        {folder}
        <span className={styles.state}>
          Folder not found · Locate it in Projects
        </span>
      </Link>
    );
  }
  if (project.status === "open") {
    return (
      <div className={styles.project} data-current="">
        <span className={styles.name}>{project.name}</span>
        {folder}
        <span className={styles.state}>Open now</span>
      </div>
    );
  }
  return (
    <button
      type="button"
      className={styles.project}
      disabled={busy}
      onClick={() => {
        onOpen(project);
      }}
    >
      <span className={styles.name}>{project.name}</span>
      {folder}
    </button>
  );
}
