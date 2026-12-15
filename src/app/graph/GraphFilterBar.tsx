import type { Ref } from "react";
import { MenuItem, MenuRadioGroup, MenuSeparator } from "../../ui/Menu";
import {
  ClearFilters,
  FilterBar,
  FilterChoices,
  FilterCount,
  FilterMenu,
  FilterMenuNote,
  FilterText,
} from "../FilterBar";
import {
  type Depth,
  type GraphFilter,
  isFiltering,
  MAX_FILTER_TEXT,
  NO_FILTER,
} from "./filter";
import type { ViewNode } from "./model";

type Reach = "any" | "1" | "2" | "3";

const REACHES: readonly (readonly [Reach, string])[] = [
  ["any", "Any distance"],
  ["1", "1 link away"],
  ["2", "Up to 2 links"],
  ["3", "Up to 3 links"],
];
const DEPTHS: Record<Exclude<Reach, "any">, Depth> = { "1": 1, "2": 2, "3": 3 };

const links = (depth: Depth) =>
  depth === 1 ? "1 link" : `${String(depth)} links`;

interface GraphFilterBarProps {
  filter: GraphFilter;
  folders: readonly string[];
  tags: readonly string[];
  /** The selected node, which "Nearby" goes around. */
  selected: ViewNode | null;
  shown: number;
  total: number;
  /** The node "Nearby" goes around is not in the graph as shown. */
  nearGone: boolean;
  field: Ref<HTMLInputElement>;
  onChange: (filter: GraphFilter) => void;
}

function summary(
  filter: GraphFilter,
  shown: number,
  total: number,
  nearGone: boolean,
): string {
  if (!isFiltering(filter)) return "";
  const { near } = filter;
  if (near !== null && nearGone) {
    return `${near.label} is not shown, so nothing is near it.`;
  }
  if (shown === 0) return "No node fits these filters.";
  const around =
    near === null ? "" : `, within ${links(near.depth)} of ${near.label}`;
  return `${String(shown)} of ${String(total)} nodes${around}`;
}

// The Graph page's filters (M5-003), built like the board's. "In folder" and "With tag"
// read differently from the header's toggles, which show or hide a kind of node.
export function GraphFilterBar({
  filter,
  folders,
  tags,
  selected,
  shown,
  total,
  nearGone,
  field,
  onChange,
}: GraphFilterBarProps) {
  const { near } = filter;
  const around = (node: ViewNode, depth: Depth) => {
    onChange({ ...filter, near: { key: node.key, label: node.label, depth } });
  };
  return (
    <FilterBar label="Filter the graph">
      <FilterText
        value={filter.text}
        maxLength={MAX_FILTER_TEXT}
        field={field}
        onChange={(text) => {
          onChange({ ...filter, text });
        }}
      />
      <FilterChoices
        label="In folder"
        choices={folders.map(
          (folder) =>
            [folder, folder === "" ? "Not in a folder" : folder] as const,
        )}
        chosen={filter.folders}
        empty="No folders yet"
        onChange={(next) => {
          onChange({ ...filter, folders: next });
        }}
      />
      <FilterChoices
        label="With tag"
        choices={tags.map((tag) => [tag, `#${tag}`] as const)}
        chosen={filter.tags}
        empty="No tags yet"
        onChange={(next) => {
          onChange({ ...filter, tags: next });
        }}
      />
      <FilterMenu
        label={near === null ? "Nearby" : `Nearby (${links(near.depth)})`}
        active={near !== null}
      >
        {near === null && selected === null ? (
          <FilterMenuNote>Select a node first</FilterMenuNote>
        ) : (
          <MenuRadioGroup<Reach>
            label="Distance"
            value={near === null ? "any" : (String(near.depth) as Reach)}
            choices={REACHES}
            onChange={(reach) => {
              if (reach === "any") {
                onChange({ ...filter, near: null });
              } else if (near !== null) {
                onChange({
                  ...filter,
                  near: { ...near, depth: DEPTHS[reach] },
                });
              } else if (selected !== null) {
                around(selected, DEPTHS[reach]);
              }
            }}
          />
        )}
        {near !== null && selected !== null && selected.key !== near.key && (
          <>
            <MenuSeparator />
            <MenuItem
              onSelect={() => {
                around(selected, near.depth);
              }}
            >
              {`Go around ${selected.label} instead`}
            </MenuItem>
          </>
        )}
      </FilterMenu>
      {isFiltering(filter) && (
        <ClearFilters
          onClear={() => {
            onChange(NO_FILTER);
          }}
        />
      )}
      <FilterCount>{summary(filter, shown, total, nearGone)}</FilterCount>
    </FilterBar>
  );
}
