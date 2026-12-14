import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { readColors } from "./colors";

/** Every color the probe was given, in order. */
let asked: string[] = [];

// A probe that records what it is set to; the computed color echoes it.
function probe(): HTMLElement {
  let color = "";
  const style = {
    get color() {
      return color;
    },
    set color(value: string) {
      asked.push(value);
      color = value;
    },
  };
  return { style } as unknown as HTMLElement;
}

function stubForced(active: boolean) {
  vi.stubGlobal(
    "matchMedia",
    (query: string) =>
      ({
        matches: active && query === "(forced-colors: active)",
      }) as MediaQueryList,
  );
}

beforeEach(() => {
  asked = [];
  vi.stubGlobal(
    "getComputedStyle",
    (element: HTMLElement) =>
      ({
        color: `computed ${element.style.color}`,
        fontFamily: "Atkinson",
      }) as CSSStyleDeclaration,
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
});

test("the drawing's colors come from the tokens, and the probe is left clean", () => {
  stubForced(false);

  const colors = readColors(probe(), "surface");

  expect(colors.background).toBe("computed var(--color-surface)");
  expect(colors.accent).toBe("computed var(--color-accent)");
  expect(colors.edge).toBe("computed var(--color-border-control)");
  expect(colors.font).toBe("Atkinson");
  expect(asked).not.toContain("Highlight");
  expect(asked[asked.length - 1]).toBe("");
});

test("in a Windows contrast theme the system colors are read instead", () => {
  stubForced(true);

  const colors = readColors(probe(), "canvas");

  expect(colors.background).toBe("computed Canvas");
  expect(colors.note).toBe("computed CanvasText");
  expect(colors.edge).toBe("computed GrayText");
  expect(colors.accent).toBe("computed Highlight");
  expect(asked.some((value) => value.startsWith("var("))).toBe(false);
});
