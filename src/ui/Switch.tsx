import { Switch as BaseSwitch } from "@base-ui/react/switch";
import styles from "./Switch.module.css";

interface SwitchProps {
  /** Id of the text that names the switch. */
  labelledBy: string;
  /** Id of the text that says what it does. */
  describedBy?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}

// Turns one thing on or off at once. Its position says the state, not only the color.
export function Switch({
  labelledBy,
  describedBy,
  checked,
  onChange,
  disabled,
}: SwitchProps) {
  return (
    <BaseSwitch.Root
      aria-labelledby={labelledBy}
      aria-describedby={describedBy}
      className={styles.track}
      checked={checked}
      onCheckedChange={(next) => {
        onChange(next);
      }}
      disabled={disabled}
    >
      <BaseSwitch.Thumb className={styles.thumb} />
    </BaseSwitch.Root>
  );
}
