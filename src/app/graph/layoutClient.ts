import type { LayoutRequest } from "./layout";

export interface LayoutJob {
  /** Positions as pairs; rejects when the worker fails or the job is cancelled. */
  result: Promise<Float32Array>;
  /** Stops the worker; a newer layout replaces this one. */
  cancel: () => void;
}

export class LayoutCancelled extends Error {
  constructor() {
    super("Layout cancelled");
    this.name = "LayoutCancelled";
  }
}

/** Lays a graph out in its own worker, which ends with the job. */
export function layoutInWorker(request: LayoutRequest): LayoutJob {
  const worker = new Worker(new URL("./layoutWorker.ts", import.meta.url), {
    type: "module",
  });
  let settle: ((error: Error) => void) | null = null;
  const result = new Promise<Float32Array>((resolve, reject) => {
    settle = reject;
    worker.onmessage = (event: MessageEvent<Float32Array>) => {
      worker.terminate();
      resolve(event.data);
    };
    worker.onerror = (event) => {
      event.preventDefault();
      worker.terminate();
      reject(new Error("The layout worker failed"));
    };
  });
  const transfer: Transferable[] = [request.radii.buffer, request.links.buffer];
  if (request.start !== undefined) transfer.push(request.start.buffer);
  worker.postMessage(request, { transfer });
  return {
    result,
    cancel: () => {
      worker.terminate();
      settle?.(new LayoutCancelled());
    },
  };
}
