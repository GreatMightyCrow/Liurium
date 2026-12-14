/** The colors the canvas draws with, resolved to values a canvas accepts. */
export interface GraphColors {
  background: string;
  edge: string;
  note: string;
  near: string;
  accent: string;
  focus: string;
  text: string;
  quiet: string;
  font: string;
}

type Part = Exclude<keyof GraphColors, "font">;

// The canvas cannot read CSS custom properties, so each token is put on a
// hidden element and read back as its computed color (ADR-0023). The element
// opts out of forced colors; in a Windows contrast theme the system colors are
// read instead, so the drawing follows the theme like the rest of the page.
const fromTokens = (
  background: "canvas" | "surface",
): Record<Part, string> => ({
  background: `var(--color-${background})`,
  edge: "var(--color-border-control)",
  note: "var(--color-text-secondary)",
  near: "var(--color-text)",
  accent: "var(--color-accent)",
  focus: "var(--color-accent-text)",
  text: "var(--color-text)",
  quiet: "var(--color-text-secondary)",
});

const forced: Record<Part, string> = {
  background: "Canvas",
  edge: "GrayText",
  note: "CanvasText",
  near: "CanvasText",
  accent: "Highlight",
  focus: "Highlight",
  text: "CanvasText",
  quiet: "CanvasText",
};

export function forcedColors(): boolean {
  return (
    typeof window.matchMedia === "function" &&
    window.matchMedia("(forced-colors: active)").matches
  );
}

/** Reads the drawing colors through `probe`, an element that is never shown. */
export function readColors(
  probe: HTMLElement,
  background: "canvas" | "surface",
): GraphColors {
  const source = forcedColors() ? forced : fromTokens(background);
  const read = (value: string): string => {
    probe.style.color = value;
    return getComputedStyle(probe).color;
  };
  const colors = Object.fromEntries(
    (Object.keys(source) as Part[]).map((part) => [part, read(source[part])]),
  ) as Record<Part, string>;
  probe.style.color = "";
  return { ...colors, font: getComputedStyle(probe).fontFamily };
}
