import type { ReactNode } from "react";
import styles from "./PageHeader.module.css";

interface PageHeaderProps {
  title: string;
  /** Controls at the end of the row, such as the Dashboard's search field. */
  actions?: ReactNode;
}

// Top row of every page. Same height as the sidebar header so both edges line up.
// The heading takes focus after a page change (useFocusPageHeading), not by Tab.
export function PageHeader({ title, actions }: PageHeaderProps) {
  return (
    <header className={styles.header}>
      <h1 className={styles.title} tabIndex={-1}>
        {title}
      </h1>
      {actions !== undefined && <div className={styles.actions}>{actions}</div>}
    </header>
  );
}
