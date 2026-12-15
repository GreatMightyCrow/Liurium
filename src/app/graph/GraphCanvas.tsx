import {
  type KeyboardEvent,
  type MouseEvent,
  type PointerEvent,
  type Ref,
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
} from "react";
import { type GraphColors, readColors } from "./colors";
import { neighbourLists, type ViewGraph } from "./model";
import {
  anyInView,
  bounds,
  type Camera,
  centerOn,
  type Direction,
  fitCamera,
  hitNode,
  inView,
  labelOrder,
  nodeRadius,
  nodeTree,
  placeLabels,
  step,
  zoomAt,
} from "./view";
import styles from "./GraphCanvas.module.css";

export interface GraphCanvasHandle {
  zoomBy: (factor: number) => void;
  fit: () => void;
  center: (index: number) => void;
}

interface GraphCanvasProps {
  graph: ViewGraph;
  /** Layout positions as pairs, one per node. */
  positions: Float32Array;
  /** The whole layout when `graph` is a filtered part of it. The view is fitted
   *  for a new layout, and stays where it is while only the part changes. */
  layout?: Float32Array;
  selected: number | null;
  onSelect: (index: number | null) => void;
  /** Open the node (a note opens on the Notes page). */
  onOpen: (index: number) => void;
  /** A click opens instead of selecting (the small local graph). */
  clickOpens?: boolean;
  /** The token behind the drawing, for the labels' outline. */
  surface?: "canvas" | "surface";
  /** Accessible name of the drawing. */
  label: string;
  /** Id of the text that explains the keys. */
  describedBy?: string;
  /** Smaller labels for the local graph. */
  compact?: boolean;
  handle?: Ref<GraphCanvasHandle>;
}

const arrows: Partial<Record<string, Direction>> = {
  ArrowLeft: "left",
  ArrowRight: "right",
  ArrowUp: "up",
  ArrowDown: "down",
};

/** A pointer moved less than this between press and release: a click. */
const CLICK_SLOP = 4;

// The graph drawn on an own canvas (ADR-0023). The camera, the pointer and the
// hover live in refs, so panning redraws without rendering React. Node names
// are untrusted: they are drawn with `fillText`, which never reads markup.
export function GraphCanvas({
  graph,
  positions,
  layout = positions,
  selected,
  onSelect,
  onOpen,
  clickOpens = false,
  surface = "canvas",
  label,
  describedBy,
  compact = false,
  handle,
}: GraphCanvasProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const probe = useRef<HTMLSpanElement>(null);
  const camera = useRef<Camera>({ x: 0, y: 0, k: 1 });
  const size = useRef({ width: 0, height: 0 });
  /** The user has not moved the view since it was fitted. */
  const fitted = useRef(true);
  const hover = useRef<number | null>(null);
  const colors = useRef<GraphColors | null>(null);
  const frame = useRef<number | null>(null);
  const drag = useRef<{
    id: number;
    x: number;
    y: number;
    moved: boolean;
  } | null>(null);
  const textWidths = useRef<Map<string, number>>(new Map());

  const radii = useMemo(
    () => Float32Array.from(graph.nodes, (node) => nodeRadius(node)),
    [graph],
  );
  const neighbours = useMemo(() => neighbourLists(graph), [graph]);
  const tree = useMemo(
    () => nodeTree(positions, graph.nodes.length),
    [positions, graph],
  );
  const order = useMemo(
    () =>
      labelOrder(
        graph.nodes.map((node) => node.weight),
        selected,
        selected === null ? [] : neighbours[selected],
      ),
    [graph, selected, neighbours],
  );

  // Everything the drawing reads, in one ref so `draw` never goes stale.
  const scene = useRef({
    graph,
    positions,
    selected,
    radii,
    neighbours,
    order,
  });
  useLayoutEffect(() => {
    scene.current = { graph, positions, selected, radii, neighbours, order };
  });

  const draw = useCallback(() => {
    frame.current = null;
    const element = canvas.current;
    const context = element?.getContext("2d") ?? null;
    const palette = colors.current;
    if (element === null || context === null || palette === null) {
      return;
    }
    const { width, height } = size.current;
    const ratio = window.devicePixelRatio || 1;
    const {
      graph: g,
      positions: p,
      selected: chosen,
      radii: r,
    } = scene.current;
    const near = new Set(
      chosen === null ? [] : scene.current.neighbours[chosen],
    );
    const cam = camera.current;
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, width, height);

    // Links: quiet ones first, those of the selected node on top in the accent.
    context.save();
    context.translate(cam.x, cam.y);
    context.scale(cam.k, cam.k);
    context.lineCap = "round";
    const hot: number[] = [];
    context.strokeStyle = palette.edge;
    context.globalAlpha = 0.55;
    for (const lineWidth of [1, 1.75, 2.5, 3]) {
      context.beginPath();
      g.edges.forEach((edge, at) => {
        if (chosen !== null && (edge.from === chosen || edge.to === chosen)) {
          if (lineWidth === 1) hot.push(at);
          return;
        }
        if (Math.min(3, 1 + (edge.count - 1) * 0.75) !== lineWidth) return;
        context.moveTo(p[2 * edge.from], p[2 * edge.from + 1]);
        context.lineTo(p[2 * edge.to], p[2 * edge.to + 1]);
      });
      context.lineWidth = lineWidth / cam.k;
      context.stroke();
    }
    context.globalAlpha = 0.9;
    context.strokeStyle = palette.accent;
    for (const at of hot) {
      const edge = g.edges[at];
      context.beginPath();
      context.moveTo(p[2 * edge.from], p[2 * edge.from + 1]);
      context.lineTo(p[2 * edge.to], p[2 * edge.to + 1]);
      context.lineWidth = Math.min(3, 1.5 + (edge.count - 1) * 0.75) / cam.k;
      context.stroke();
    }
    context.globalAlpha = 1;

    // Nodes: the kind shows in the shape, so it holds in contrast themes.
    const minimum = 1.5 / cam.k;
    g.nodes.forEach((node, index) => {
      const x = p[2 * index];
      const y = p[2 * index + 1];
      const radius = Math.max(r[index], minimum);
      const ink =
        index === chosen
          ? palette.accent
          : near.has(index) || index === hover.current
            ? palette.near
            : palette.note;
      context.beginPath();
      if (node.kind === "tag") {
        const side = radius * 1.15;
        context.moveTo(x, y - side * 1.41);
        context.lineTo(x + side * 1.41, y);
        context.lineTo(x, y + side * 1.41);
        context.lineTo(x - side * 1.41, y);
        context.closePath();
      } else if (node.kind === "task") {
        context.rect(x - radius, y - radius, 2 * radius, 2 * radius);
      } else {
        context.arc(x, y, radius, 0, 2 * Math.PI);
      }
      if (node.kind === "note") {
        context.fillStyle = ink;
        context.fill();
      } else {
        context.fillStyle = palette.background;
        context.fill();
        context.setLineDash(
          node.kind === "missing" ? [2.5 / cam.k, 2 / cam.k] : [],
        );
        context.lineWidth = 1.5 / cam.k;
        context.strokeStyle = ink;
        context.stroke();
        context.setLineDash([]);
      }
    });
    const focused = document.activeElement === element;
    if (chosen !== null && focused) {
      context.beginPath();
      context.arc(
        p[2 * chosen],
        p[2 * chosen + 1],
        Math.max(r[chosen], minimum) + 5 / cam.k,
        0,
        2 * Math.PI,
      );
      context.lineWidth = 2 / cam.k;
      context.strokeStyle = palette.focus;
      context.stroke();
    }
    context.restore();

    // Labels in screen pixels; one that would overlap another is left out.
    const size12 = compact ? 11 : 12;
    const fontFor = (index: number) =>
      index === chosen
        ? `600 ${String(size12 + 1)}px ${palette.font}`
        : `${String(size12)}px ${palette.font}`;
    const widthOf = (index: number) => {
      const font = fontFor(index);
      const key = `${font}\n${g.nodes[index].label}`;
      let value = textWidths.current.get(key);
      if (value === undefined) {
        context.font = font;
        value = context.measureText(g.nodes[index].label).width;
        textWidths.current.set(key, value);
      }
      return value;
    };
    const wanted = scene.current.order.filter(
      (index) =>
        index === chosen ||
        index === hover.current ||
        near.has(index) ||
        r[index] * cam.k >= 3,
    );
    if (hover.current !== null && hover.current !== chosen) {
      const at = wanted.indexOf(hover.current);
      if (at > 0) {
        wanted.splice(at, 1);
        wanted.splice(chosen === null ? 0 : 1, 0, hover.current);
      }
    }
    const spots = placeLabels(
      wanted,
      p,
      r,
      cam,
      width,
      height,
      widthOf,
      size12 + 4,
      400,
    );
    context.textAlign = "center";
    context.textBaseline = "top";
    context.lineJoin = "round";
    context.lineWidth = 4;
    context.strokeStyle = palette.background;
    for (const spot of spots) {
      const index = spot.index;
      context.font = fontFor(index);
      context.fillStyle =
        index === chosen || near.has(index) || index === hover.current
          ? palette.text
          : palette.quiet;
      context.strokeText(g.nodes[index].label, spot.x, spot.y);
      context.fillText(g.nodes[index].label, spot.x, spot.y);
    }
  }, [compact]);

  const schedule = useCallback(() => {
    if (frame.current !== null) return;
    if (typeof window.requestAnimationFrame === "function") {
      frame.current = window.requestAnimationFrame(draw);
    } else {
      draw();
    }
  }, [draw]);

  const fit = useCallback(() => {
    const { width, height } = size.current;
    if (width === 0 || height === 0) return;
    camera.current = fitCamera(
      bounds(scene.current.positions, scene.current.radii),
      width,
      height,
      compact ? 24 : 48,
    );
    fitted.current = true;
    schedule();
  }, [compact, schedule]);

  const center = useCallback(
    (index: number) => {
      const { width, height } = size.current;
      const p = scene.current.positions;
      camera.current = centerOn(
        camera.current,
        p[2 * index],
        p[2 * index + 1],
        width,
        height,
      );
      fitted.current = false;
      schedule();
    },
    [schedule],
  );

  const zoomBy = useCallback(
    (factor: number) => {
      const { width, height } = size.current;
      camera.current = zoomAt(camera.current, factor, width / 2, height / 2);
      fitted.current = false;
      schedule();
    },
    [schedule],
  );

  useImperativeHandle(handle, () => ({ zoomBy, fit, center }), [
    zoomBy,
    fit,
    center,
  ]);

  // A new layout shows whole. While filtering, nodes keep their places, so the
  // view moves only when it would show none of those that are left.
  const fittedFor = useRef<Float32Array | null>(null);
  useEffect(() => {
    hover.current = null;
    if (fittedFor.current !== layout) {
      fittedFor.current = layout;
      textWidths.current.clear();
      fit();
      return;
    }
    const { width, height } = size.current;
    if (
      positions.length > 0 &&
      !anyInView(camera.current, positions, width, height)
    ) {
      fit();
    } else {
      // A resize must not fit the view to what is left either: the filter row
      // itself may take a second line and make the drawing smaller.
      fitted.current = false;
      schedule();
    }
  }, [positions, layout, fit, schedule]);

  // The selected node stays in view, also when chosen from a list. Goes by the
  // node, not by its place, which changes while filtering.
  const selectedKey = selected === null ? null : graph.nodes[selected].key;
  useEffect(() => {
    const { width, height } = size.current;
    const { positions: p, selected: chosen } = scene.current;
    if (
      selectedKey !== null &&
      chosen !== null &&
      width > 0 &&
      !inView(
        camera.current,
        p[2 * chosen],
        p[2 * chosen + 1],
        width,
        height,
        24,
      )
    ) {
      center(chosen);
    }
    schedule();
  }, [selectedKey, center, schedule]);

  // Size in device pixels, kept in step with the element.
  useEffect(() => {
    const element = canvas.current;
    if (element === null || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => {
      const ratio = window.devicePixelRatio || 1;
      const width = element.clientWidth;
      const height = element.clientHeight;
      size.current = { width, height };
      element.width = Math.round(width * ratio);
      element.height = Math.round(height * ratio);
      if (fitted.current) fit();
      else schedule();
    });
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  }, [fit, schedule]);

  // Colors follow the mode, the accent, the base and Windows contrast themes.
  useEffect(() => {
    const element = probe.current;
    if (element === null) return;
    const refresh = () => {
      colors.current = readColors(element, surface);
      textWidths.current.clear();
      schedule();
    };
    refresh();
    const observer = new MutationObserver(refresh);
    observer.observe(document.documentElement, { attributes: true });
    const queries =
      typeof window.matchMedia === "function"
        ? ["(forced-colors: active)", "(prefers-color-scheme: dark)"].map(
            (query) => window.matchMedia(query),
          )
        : [];
    for (const query of queries) query.addEventListener("change", refresh);
    return () => {
      observer.disconnect();
      for (const query of queries) query.removeEventListener("change", refresh);
    };
  }, [surface, schedule]);

  // Wheel zoom needs a listener that may cancel scrolling.
  useEffect(() => {
    const element = canvas.current;
    if (element === null) return;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const box = element.getBoundingClientRect();
      camera.current = zoomAt(
        camera.current,
        Math.exp(-event.deltaY * 0.0015),
        event.clientX - box.left,
        event.clientY - box.top,
      );
      fitted.current = false;
      schedule();
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => {
      element.removeEventListener("wheel", wheel);
    };
  }, [schedule]);

  useEffect(
    () => () => {
      if (frame.current !== null) window.cancelAnimationFrame(frame.current);
    },
    [],
  );

  const pointAt = (event: PointerEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return { x: event.clientX - box.left, y: event.clientY - box.top };
  };
  const nodeAt = (x: number, y: number) =>
    hitNode(tree, positions, radii, camera.current, x, y);

  const pointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = {
      id: event.pointerId,
      x: event.clientX,
      y: event.clientY,
      moved: false,
    };
  };
  const pointerMove = (event: PointerEvent<HTMLCanvasElement>) => {
    const current = drag.current;
    if (current !== null && current.id === event.pointerId) {
      const dx = event.clientX - current.x;
      const dy = event.clientY - current.y;
      if (!current.moved && Math.hypot(dx, dy) < CLICK_SLOP) return;
      current.moved = true;
      current.x = event.clientX;
      current.y = event.clientY;
      camera.current = {
        ...camera.current,
        x: camera.current.x + dx,
        y: camera.current.y + dy,
      };
      fitted.current = false;
      schedule();
      return;
    }
    const point = pointAt(event);
    const found = nodeAt(point.x, point.y);
    if (found !== hover.current) {
      hover.current = found;
      if (found === null) delete event.currentTarget.dataset.hover;
      else event.currentTarget.dataset.hover = "";
      schedule();
    }
  };
  const pointerUp = (event: PointerEvent<HTMLCanvasElement>) => {
    const current = drag.current;
    drag.current = null;
    if (current === null || current.id !== event.pointerId || current.moved)
      return;
    const point = pointAt(event);
    const found = nodeAt(point.x, point.y);
    if (found !== null && clickOpens) {
      onOpen(found);
    } else {
      onSelect(found);
    }
  };
  const doubleClick = (event: MouseEvent<HTMLCanvasElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const found = nodeAt(event.clientX - box.left, event.clientY - box.top);
    if (found !== null && !clickOpens) onOpen(found);
  };

  const keyDown = (event: KeyboardEvent<HTMLCanvasElement>) => {
    const direction = arrows[event.key];
    const count = graph.nodes.length;
    if (direction !== undefined) {
      event.preventDefault();
      if (count === 0) return;
      if (selected === null) {
        onSelect(order[0] ?? 0);
        return;
      }
      const next = step(
        positions,
        count,
        selected,
        neighbours[selected],
        direction,
      );
      if (next !== null) onSelect(next);
      return;
    }
    switch (event.key) {
      case "Enter":
        if (selected !== null) {
          event.preventDefault();
          onOpen(selected);
        }
        return;
      case "Escape":
        if (selected !== null && !clickOpens) {
          event.preventDefault();
          onSelect(null);
        }
        return;
      case "+":
      case "=":
        event.preventDefault();
        zoomBy(1.25);
        return;
      case "-":
        event.preventDefault();
        zoomBy(0.8);
        return;
      case "0":
        event.preventDefault();
        fit();
        return;
    }
  };

  return (
    <div className={styles.frame}>
      <canvas
        ref={canvas}
        className={styles.canvas}
        role="application"
        aria-roledescription="graph"
        aria-label={label}
        aria-describedby={describedBy}
        tabIndex={0}
        onPointerDown={pointerDown}
        onPointerMove={pointerMove}
        onPointerUp={pointerUp}
        onPointerCancel={() => {
          drag.current = null;
        }}
        onPointerLeave={(event) => {
          if (hover.current !== null && drag.current === null) {
            hover.current = null;
            delete event.currentTarget.dataset.hover;
            schedule();
          }
        }}
        onDoubleClick={doubleClick}
        onKeyDown={keyDown}
        onFocus={schedule}
        onBlur={schedule}
      />
      <span ref={probe} className={styles.probe} aria-hidden />
    </div>
  );
}
