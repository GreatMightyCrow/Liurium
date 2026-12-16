import styles from "./AgentTile.module.css";
import { agentMark } from "./words";

/** An agent's initials on its color. The name stands beside it or is said around it. */
export function AgentTile({
  name,
  size = "md",
}: {
  name: string;
  size?: "md" | "sm";
}) {
  const { letters, tone } = agentMark(name);
  return (
    <span
      aria-hidden
      className={`${styles.tile} ${styles[size]} ${styles[tone]}`}
    >
      {letters}
    </span>
  );
}
