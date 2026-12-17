import type { ReactNode } from "react";
import type { FrameStyle } from "../app/frameStyle";
import type { ColumnView } from "../app/layoutChoice";
import { type Column, Divider } from "./Divider";
import styles from "./AppShell.module.css";

interface AppShellProps {
  frame: FrameStyle;
  /** Shown in the title bar of the Liurium frame. */
  title: string;
  /** App icon in the title bar; follows the theme like the window icon. */
  icon: string;
  /** Minimize, maximize, close; only rendered for the custom frames. */
  windowControls: ReactNode;
  sidebar: ReactNode;
  /** The sidebar shows only its icons (M3-014). */
  sidebarCollapsed?: boolean;
  /** Its width when it is not collapsed, and what the shell needs for it (M5-017). */
  sidebarWidth: [Column, ColumnView];
  statusBar: ReactNode;
  children: ReactNode;
}

const frameClass: Record<FrameStyle, string | undefined> = {
  native: undefined,
  liurium: styles.liuriumFrame,
  hidden: undefined,
};

// Window layout. Sidebar and main area scroll on their own; the page itself never does.
// The window buttons come last in the markup, so they are last in tab order too;
// the grid places them top right. `data-frame` lets sidebar and page header turn
// into the drag area of the hidden frame.
export function AppShell({
  frame,
  title,
  icon,
  windowControls,
  sidebar,
  sidebarCollapsed = false,
  sidebarWidth: [column, width],
  statusBar,
  children,
}: AppShellProps) {
  return (
    <div
      className={[styles.shell, frameClass[frame]].join(" ")}
      {...width}
      data-frame={frame}
      data-sidebar={sidebarCollapsed ? "collapsed" : undefined}
    >
      {/* Hidden from screen readers: Windows already announces the window title. */}
      {frame === "liurium" && (
        <div className={styles.titleBar} data-testid="title-bar" aria-hidden>
          <img className={styles.appIcon} src={icon} alt="" draggable={false} />
          <span>{title}</span>
        </div>
      )}
      <nav aria-label="Primary" className={styles.sidebar}>
        <div className={styles.sidebarContent}>{sidebar}</div>
        {!sidebarCollapsed && (
          <Divider label="Sidebar width" column={column} of="before" />
        )}
      </nav>
      <main className={styles.main}>{children}</main>
      <footer aria-label="Status bar" className={styles.statusBar}>
        {statusBar}
      </footer>
      {frame !== "native" && (
        <div className={styles.windowControls}>{windowControls}</div>
      )}
    </div>
  );
}
