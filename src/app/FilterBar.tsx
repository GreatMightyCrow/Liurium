import { ChevronDown } from "lucide-react";
import type { ReactNode, Ref } from "react";
import { Button } from "../ui/Button";
import { Menu, MenuCheckboxItem, MenuItem } from "../ui/Menu";
import styles from "./FilterBar.module.css";

// The parts of a row of filters, used on the board (M4-008) and in the graph
// (M5-003), so both look and work the same.

export function FilterBar({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) {
  return (
    <div className={styles.bar} role="search" aria-label={label}>
      {children}
    </div>
  );
}

/** The text filter. Escape empties it. */
export function FilterText({
  value,
  maxLength,
  field,
  onChange,
}: {
  value: string;
  maxLength: number;
  field?: Ref<HTMLInputElement>;
  onChange: (text: string) => void;
}) {
  return (
    <input
      ref={field}
      className={styles.field}
      type="search"
      aria-label="Filter by text"
      placeholder="Filter by text"
      autoComplete="off"
      spellCheck={false}
      maxLength={maxLength}
      value={value}
      onChange={(event) => {
        onChange(event.target.value);
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape" && value !== "") {
          event.preventDefault();
          event.stopPropagation();
          onChange("");
        }
      }}
    />
  );
}

/** A menu that says in words and in color whether it filters. */
export function FilterMenu({
  label,
  active,
  children,
}: {
  label: string;
  active: boolean;
  children: ReactNode;
}) {
  return (
    <Menu
      trigger={
        <Button
          variant="ghost"
          size="sm"
          className={styles.choice}
          data-active={active ? "" : undefined}
        >
          {label}
          <ChevronDown className={styles.mark} strokeWidth={1.5} aria-hidden />
        </Button>
      }
    >
      {children}
    </Menu>
  );
}

/** A menu line that only says why there is nothing to choose. */
export function FilterMenuNote({ children }: { children: ReactNode }) {
  return (
    <MenuItem
      disabled
      onSelect={() => {
        // Nothing to choose.
      }}
    >
      {children}
    </MenuItem>
  );
}

function toggled<T>(list: readonly T[], item: T, on: boolean): T[] {
  return on ? [...list, item] : list.filter((one) => one !== item);
}

interface FilterChoicesProps<T> {
  label: string;
  choices: readonly (readonly [T, string])[];
  chosen: readonly T[];
  /** Shown when there is nothing to choose. */
  empty?: string;
  onChange: (next: T[]) => void;
}

/** A menu in which several choices can be ticked. */
export function FilterChoices<T extends string>({
  label,
  choices,
  chosen,
  empty,
  onChange,
}: FilterChoicesProps<T>) {
  const active = chosen.length > 0;
  return (
    <FilterMenu
      label={active ? `${label} (${String(chosen.length)})` : label}
      active={active}
    >
      {choices.length === 0 && <FilterMenuNote>{empty}</FilterMenuNote>}
      {choices.map(([value, name]) => (
        <MenuCheckboxItem
          key={value}
          checked={chosen.includes(value)}
          onCheckedChange={(on) => {
            onChange(toggled(chosen, value, on));
          }}
        >
          {name}
        </MenuCheckboxItem>
      ))}
    </FilterMenu>
  );
}

export function ClearFilters({ onClear }: { onClear: () => void }) {
  return (
    <Button variant="ghost" size="sm" onClick={onClear}>
      Clear filters
    </Button>
  );
}

/** How much the filters leave, read out when it changes. */
export function FilterCount({ children }: { children: ReactNode }) {
  return (
    <p className={styles.count} role="status">
      {children}
    </p>
  );
}
