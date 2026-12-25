import { Radio } from "@base-ui/react/radio";
import { RadioGroup as BaseRadioGroup } from "@base-ui/react/radio-group";
import { type ReactNode, useId } from "react";
import styles from "./RadioGroup.module.css";

export interface RadioOption<T extends string> {
  value: T;
  label: string;
  /** Shown before the label, hidden from screen readers (the label says it). */
  mark?: ReactNode;
  /** A line below the label that says what the option means. */
  description?: string;
  /** Cannot be chosen now; the page says why. */
  disabled?: boolean;
}

interface RadioGroupProps<T extends string> {
  /** Names the group for screen readers and above the options. */
  label: string;
  value: T;
  options: readonly RadioOption<T>[];
  onChange: (value: T) => void;
  disabled?: boolean;
}

// Arrow keys move between options and choose at once; Tab leaves the group.
export function RadioGroup<T extends string>({
  label,
  value,
  options,
  onChange,
  disabled,
}: RadioGroupProps<T>) {
  const labelId = useId();
  return (
    <div className={styles.group}>
      <span id={labelId} className={styles.label}>
        {label}
      </span>
      <BaseRadioGroup
        aria-labelledby={labelId}
        className={styles.options}
        value={value}
        onValueChange={(next: T) => {
          onChange(next);
        }}
        disabled={disabled}
      >
        {options.map((option) => (
          <Option key={option.value} option={option} />
        ))}
      </BaseRadioGroup>
    </div>
  );
}

function Option<T extends string>({ option }: { option: RadioOption<T> }) {
  const nameId = useId();
  const descriptionId = useId();
  const { description } = option;
  return (
    <label
      className={styles.option}
      data-described={description === undefined ? undefined : ""}
      data-disabled={option.disabled === true ? "" : undefined}
    >
      <Radio.Root
        value={option.value}
        className={styles.radio}
        disabled={option.disabled}
        // Its name is the label alone; the line below describes it.
        aria-labelledby={description === undefined ? undefined : nameId}
        aria-describedby={description === undefined ? undefined : descriptionId}
      >
        <Radio.Indicator className={styles.indicator} />
      </Radio.Root>
      {option.mark !== undefined && (
        <span className={styles.mark} aria-hidden="true">
          {option.mark}
        </span>
      )}
      {description === undefined ? (
        option.label
      ) : (
        <span className={styles.text}>
          <span id={nameId} className={styles.name}>
            {option.label}
          </span>
          <span id={descriptionId} className={styles.description}>
            {description}
          </span>
        </span>
      )}
    </label>
  );
}
