import { vi } from "vitest";

class ImmediateResizeObserver {
  constructor(private readonly callback: ResizeObserverCallback) {}
  observe() {
    this.callback([], this);
  }
  disconnect() {}
  unobserve() {}
}

/**
 * jsdom has no canvas drawing and no layout. This gives every canvas a 2D
 * context that records the text it is asked to write, makes elements
 * 800 × 600, and reports that size at once. Undo with `vi.restoreAllMocks()`
 * and `vi.unstubAllGlobals()`.
 */
export function fakeCanvas(): { written: string[] } {
  const written: string[] = [];
  const context = (): CanvasRenderingContext2D => {
    const state: Record<string | symbol, unknown> = {};
    return new Proxy(state, {
      get(target, name) {
        if (name === "measureText") {
          return (text: string) => ({ width: text.length * 6 });
        }
        if (name === "fillText") {
          return (text: string) => {
            written.push(text);
          };
        }
        if (name in target) return target[name];
        return () => {};
      },
      set(target, name, value) {
        target[name] = value;
        return true;
      },
    }) as unknown as CanvasRenderingContext2D;
  };
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(() =>
    context(),
  );
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(800);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(600);
  vi.stubGlobal("ResizeObserver", ImmediateResizeObserver);
  return { written };
}
