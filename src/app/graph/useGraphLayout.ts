import { useEffect, useRef, useState } from "react";
import { LayoutCancelled, layoutInWorker } from "./layoutClient";
import type { ViewGraph } from "./model";
import { nodeRadius } from "./view";

export type Placed =
  | { status: "arranging" }
  | { status: "failed" }
  | { status: "ready"; graph: ViewGraph; positions: Float32Array };

/**
 * Lays `graph` out in a worker. Nodes that were placed before start where
 * they were, so showing a kind again or a changed note moves little.
 */
export function useGraphLayout(
  graph: ViewGraph | null,
  pinned?: number,
): Placed {
  const [placed, setPlaced] = useState<
    | { status: "failed"; graph: ViewGraph }
    | { status: "ready"; graph: ViewGraph; positions: Float32Array }
    | null
  >(null);
  const last = useRef(new Map<string, [number, number]>());

  useEffect(() => {
    if (graph === null) {
      return;
    }
    const count = graph.nodes.length;
    const radii = Float32Array.from(graph.nodes, (node) => nodeRadius(node));
    const links = new Uint32Array(2 * graph.edges.length);
    graph.edges.forEach((edge, at) => {
      links[2 * at] = edge.from;
      links[2 * at + 1] = edge.to;
    });
    const start = new Float32Array(2 * count).fill(NaN);
    graph.nodes.forEach((node, index) => {
      const known = last.current.get(node.key);
      if (known !== undefined) {
        start[2 * index] = known[0];
        start[2 * index + 1] = known[1];
      }
    });
    const job = layoutInWorker({ radii, links, start, pinned });
    job.result.then(
      (positions) => {
        const known = new Map<string, [number, number]>();
        graph.nodes.forEach((node, index) => {
          known.set(node.key, [positions[2 * index], positions[2 * index + 1]]);
        });
        last.current = known;
        setPlaced({ status: "ready", graph, positions });
      },
      (reason: unknown) => {
        if (!(reason instanceof LayoutCancelled)) {
          setPlaced({ status: "failed", graph });
        }
      },
    );
    return () => {
      job.cancel();
    };
  }, [graph, pinned]);

  if (placed === null || placed.graph !== graph) {
    return { status: "arranging" };
  }
  return placed.status === "failed" ? { status: "failed" } : placed;
}
