import { afterEach, expect, test, vi } from "vitest";
import { LayoutCancelled, layoutInWorker } from "./layoutClient";

// jsdom has no workers; this stand-in records what the client does with one.
class FakeWorker {
  static made: FakeWorker[] = [];
  url: string;
  options: WorkerOptions | undefined;
  sent: { message: unknown; options: unknown }[] = [];
  terminated = false;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;

  constructor(url: URL | string, options?: WorkerOptions) {
    this.url = String(url);
    this.options = options;
    FakeWorker.made.push(this);
  }

  postMessage(message: unknown, options?: unknown) {
    this.sent.push({ message, options });
  }

  terminate() {
    this.terminated = true;
  }
}

afterEach(() => {
  FakeWorker.made = [];
  vi.unstubAllGlobals();
});

const request = () => ({
  radii: new Float32Array([5, 5]),
  links: new Uint32Array([0, 1]),
});

test("the layout runs in a module worker from its own file and ends it after", async () => {
  vi.stubGlobal("Worker", FakeWorker);
  const job = layoutInWorker(request());
  const [worker] = FakeWorker.made;

  expect(worker.url).toMatch(/\/layoutWorker\.ts\b/);
  expect(worker.options).toEqual({ type: "module" });
  expect(worker.sent).toHaveLength(1);
  const options = worker.sent[0].options as { transfer: ArrayBuffer[] };
  expect(options.transfer).toHaveLength(2);

  const positions = new Float32Array([1, 2, 3, 4]);
  worker.onmessage?.(new MessageEvent("message", { data: positions }));
  expect(await job.result).toBe(positions);
  expect(worker.terminated).toBe(true);
});

test("a failing worker rejects; a cancelled job rejects as cancelled", async () => {
  vi.stubGlobal("Worker", FakeWorker);
  const failing = layoutInWorker(request());
  FakeWorker.made[0].onerror?.(new ErrorEvent("error"));
  await expect(failing.result).rejects.toThrow("The layout worker failed");
  expect(FakeWorker.made[0].terminated).toBe(true);

  const cancelled = layoutInWorker(request());
  cancelled.cancel();
  await expect(cancelled.result).rejects.toBeInstanceOf(LayoutCancelled);
  expect(FakeWorker.made[1].terminated).toBe(true);
});
