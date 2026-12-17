import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import { Profiler } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { useColumn } from "../app/layoutChoice";
import { axeViolations } from "../test/axe";
import { Divider } from "./Divider";

const PROPERTY = "--width-notes-list";
const KEY = "liurium.width.notes-list";

beforeEach(() => {
  HTMLElement.prototype.setPointerCapture = () => {};
});

afterEach(() => {
  window.localStorage.clear();
  vi.restoreAllMocks();
});

/** A view with a column on one side of the divider. */
function View({ of = "before" }: { of?: "before" | "after" }) {
  const [column, view] = useColumn("notes-list");
  return (
    <main data-testid="view" {...view}>
      <div />
      <Divider label="Note list width" column={column} of={of} />
      <div />
    </main>
  );
}

const divider = () =>
  screen.getByRole("separator", { name: "Note list width" });
const shown = () => screen.getByTestId("view").style.getPropertyValue(PROPERTY);
const value = () => divider().getAttribute("aria-valuenow");

function press(x: number, button = 0) {
  fireEvent.pointerDown(divider(), { button, clientX: x, clientY: 0 });
}
function move(x: number) {
  fireEvent.pointerMove(window, { clientX: x, clientY: 0 });
}
function letGo() {
  fireEvent.pointerUp(window);
}

test("dragging shows the new width at once and remembers it when let go", async () => {
  const draw = vi.fn();
  render(
    <Profiler id="view" onRender={draw}>
      <View />
    </Profiler>,
  );
  expect(shown()).toBe("");
  expect(value()).toBe("280");
  expect(await axeViolations()).toEqual([]);

  draw.mockClear();
  press(500);
  move(540);
  expect(shown()).toBe("320px");
  move(560);
  expect(shown()).toBe("340px");
  // The page is not drawn anew, and nothing is remembered, until the end.
  expect(draw).not.toHaveBeenCalled();
  expect(window.localStorage.getItem(KEY)).toBeNull();
  letGo();
  expect(shown()).toBe("340px");
  expect(value()).toBe("340");
  expect(divider().getAttribute("aria-valuetext")).toBe("340 pixels");
  expect(window.localStorage.getItem(KEY)).toBe("340");

  cleanup();
  render(<View />);
  expect(shown()).toBe("340px");
});

test("a column after the divider gets wider to the left", () => {
  render(<View of="after" />);
  press(500);
  move(460);
  letGo();
  expect(value()).toBe("320");
  fireEvent.keyDown(divider(), { key: "ArrowLeft" });
  expect(value()).toBe("336");
  fireEvent.keyDown(divider(), { key: "ArrowRight" });
  expect(value()).toBe("320");
});

test("no column gets lost or takes everything", () => {
  render(<View />);
  press(500);
  move(-2000);
  expect(shown()).toBe("200px");
  move(5000);
  expect(shown()).toBe("520px");
  letGo();
  expect(value()).toBe("520");
});

test("Escape while dragging brings the old width back", () => {
  render(<View />);
  press(500);
  move(540);
  fireEvent.keyDown(window, { key: "Escape" });
  letGo();
  expect(shown()).toBe("");
  expect(window.localStorage.getItem(KEY)).toBeNull();

  fireEvent.keyDown(divider(), { key: "ArrowRight" });
  press(500);
  move(540);
  fireEvent.keyDown(window, { key: "Escape" });
  expect(shown()).toBe("296px");
  expect(divider().dataset.dragging).toBeUndefined();
});

test("a click or another button changes nothing, a double click goes back", () => {
  render(<View />);
  press(500);
  move(502);
  letGo();
  press(500, 2);
  move(600);
  letGo();
  expect(shown()).toBe("");

  fireEvent.keyDown(divider(), { key: "End" });
  expect(value()).toBe("520");
  fireEvent.doubleClick(divider());
  expect(value()).toBe("280");
  expect(shown()).toBe("");
  expect(window.localStorage.getItem(KEY)).toBeNull();
});

test("the keyboard reaches every width and leaves other shortcuts alone", () => {
  render(<View />);
  divider().focus();
  expect(document.activeElement).toBe(divider());
  expect(fireEvent.keyDown(divider(), { key: "Home" })).toBe(false);
  expect(value()).toBe("200");
  fireEvent.keyDown(divider(), { key: "ArrowLeft" });
  expect(value()).toBe("200");
  // Alt + Left goes back a page.
  const back = { key: "ArrowLeft", altKey: true };
  fireEvent.keyDown(divider(), { key: "End" });
  expect(fireEvent.keyDown(divider(), back)).toBe(true);
  expect(value()).toBe("520");
  expect(fireEvent.keyDown(divider(), { key: "Tab" })).toBe(true);
});

test("a column the window makes narrower is moved from where it shows", () => {
  window.localStorage.setItem(KEY, "520");
  render(<View />);
  const column = screen.getByTestId("view").children[0];
  vi.spyOn(column, "getBoundingClientRect").mockReturnValue(
    new DOMRect(0, 0, 300, 100),
  );
  press(500);
  move(490);
  letGo();
  expect(value()).toBe("290");
});

test("leaving the page ends a drag", () => {
  const { unmount } = render(<View />);
  press(500);
  move(540);
  act(unmount);
  letGo();
  expect(window.localStorage.getItem(KEY)).toBeNull();
});
