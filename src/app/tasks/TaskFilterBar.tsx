import type { Ref } from "react";
import type { TaskPriority } from "../../lib/ipc/commands";
import {
  ClearFilters,
  FilterBar,
  FilterChoices,
  FilterCount,
  FilterText,
} from "../FilterBar";
import {
  type DueChoice,
  isFiltering,
  MAX_FILTER_TEXT,
  NO_FILTER,
  type TaskFilter,
} from "./filter";
import styles from "./TaskFilterBar.module.css";

const PRIORITIES: readonly (readonly [TaskPriority, string])[] = [
  ["high", "High"],
  ["medium", "Medium"],
  ["low", "Low"],
  ["none", "No priority"],
];

const DUE: readonly (readonly [DueChoice, string])[] = [
  ["overdue", "Overdue"],
  ["today", "Today"],
  ["week", "This week"],
  ["none", "No date"],
];

interface TaskFilterBarProps {
  filter: TaskFilter;
  tags: readonly string[];
  shown: number;
  total: number;
  /** The last task added does not fit the filters, so it cannot be seen. */
  addedHidden: boolean;
  searchFailed: boolean;
  field: Ref<HTMLInputElement>;
  onChange: (filter: TaskFilter) => void;
}

function summary(filtering: boolean, shown: number, total: number): string {
  if (!filtering) {
    return "";
  }
  return shown === 0
    ? "No task fits these filters."
    : `${String(shown)} of ${String(total)} tasks`;
}

// One way in for every filter, always in the same place (M4-008). What is active says
// so in words, so it also holds in contrast themes and for screen readers.
export function TaskFilterBar({
  filter,
  tags,
  shown,
  total,
  addedHidden,
  searchFailed,
  field,
  onChange,
}: TaskFilterBarProps) {
  const filtering = isFiltering(filter);
  return (
    <FilterBar label="Filter tasks">
      <FilterText
        value={filter.text}
        maxLength={MAX_FILTER_TEXT}
        field={field}
        onChange={(text) => {
          onChange({ ...filter, text });
        }}
      />
      <FilterChoices
        label="Tags"
        choices={tags.map((tag) => [tag, `#${tag}`] as const)}
        chosen={filter.tags}
        empty="No tags yet"
        onChange={(next) => {
          onChange({ ...filter, tags: next });
        }}
      />
      <FilterChoices
        label="Priority"
        choices={PRIORITIES}
        chosen={filter.priorities}
        onChange={(next) => {
          onChange({ ...filter, priorities: next });
        }}
      />
      <FilterChoices
        label="Due"
        choices={DUE}
        chosen={filter.due}
        onChange={(next) => {
          onChange({ ...filter, due: next });
        }}
      />
      {filtering && (
        <ClearFilters
          onClear={() => {
            onChange(NO_FILTER);
          }}
        />
      )}
      <FilterCount>
        {summary(filtering, shown, total)}
        {addedHidden && " The new task is hidden by the filters."}
      </FilterCount>
      {searchFailed && (
        <p className={styles.problem} role="alert">
          Descriptions could not be searched. Only titles and tags are filtered.
        </p>
      )}
    </FilterBar>
  );
}
