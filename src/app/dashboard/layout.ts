import type { WidgetPlace } from "../../lib/ipc/commands";
import type { WidgetDefinition } from "./widget";

/** A widget of this version in its place, shown or hidden. */
export interface Arranged {
  widget: WidgetDefinition;
  shown: boolean;
}

/** The stored arrangement applied to this version's widgets (M4-007). Stored widgets
 *  come first in their order; widgets the store does not name yet (new in this
 *  version) follow in their own order and show. Ids this version does not know are
 *  left out here and kept by `toStored`. */
export function arrange(
  widgets: readonly WidgetDefinition[],
  stored: readonly WidgetPlace[],
): Arranged[] {
  const byId = new Map(widgets.map((widget) => [widget.id, widget]));
  const placed: Arranged[] = [];
  const seen = new Set<string>();
  for (const place of stored) {
    const widget = byId.get(place.id);
    if (widget !== undefined && !seen.has(place.id)) {
      placed.push({ widget, shown: place.shown });
      seen.add(place.id);
    }
  }
  for (const widget of widgets) {
    if (!seen.has(widget.id)) {
      placed.push({ widget, shown: true });
    }
  }
  return placed;
}

/** What to save: this version's widgets in their new order, then the stored ids
 *  this version does not know, so a newer version's widgets are not lost. */
export function toStored(
  arranged: readonly Arranged[],
  stored: readonly WidgetPlace[],
): WidgetPlace[] {
  const known = new Set(arranged.map((each) => each.widget.id));
  return [
    ...arranged.map((each) => ({ id: each.widget.id, shown: each.shown })),
    ...stored.filter((place) => !known.has(place.id)),
  ];
}

/** The list with the widget at `from` moved to `to`. */
export function moved<T>(list: readonly T[], from: number, to: number): T[] {
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}
