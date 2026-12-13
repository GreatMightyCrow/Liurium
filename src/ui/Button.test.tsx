import { act, fireEvent, render, screen } from "@testing-library/react";
import { Trash2 } from "lucide-react";
import { expect, test, vi } from "vitest";
import { axeViolations } from "../test/axe";
import { Button } from "./Button";
import { IconButton } from "./IconButton";
import { TooltipProvider } from "./Tooltip";

test("a button does not submit forms unless asked to", () => {
  render(<Button>Save</Button>);
  expect(
    screen.getByRole("button", { name: "Save" }).getAttribute("type"),
  ).toBe("button");
});

test("a disabled button ignores clicks", () => {
  const onClick = vi.fn();
  render(
    <Button disabled onClick={onClick}>
      Save
    </Button>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  expect(onClick).not.toHaveBeenCalled();
});

test("an icon button is named by its label, the icon stays hidden", () => {
  const onClick = vi.fn();
  render(
    <TooltipProvider>
      <IconButton icon={Trash2} label="Delete note" onClick={onClick} />
    </TooltipProvider>,
  );
  const button = screen.getByRole("button", { name: "Delete note" });
  expect(button.querySelector("svg")?.getAttribute("aria-hidden")).toBe("true");
  fireEvent.click(button);
  expect(onClick).toHaveBeenCalledOnce();
});

test("an icon button's open tooltip stays out of the accessibility tree", async () => {
  render(
    <TooltipProvider>
      <main>
        <IconButton icon={Trash2} label="Delete note" />
      </main>
    </TooltipProvider>,
  );
  const button = screen.getByRole("button", { name: "Delete note" });
  // Keyboard focus opens the tooltip at once, in a portal outside `main`.
  act(() => {
    button.focus();
  });
  const text = await screen.findByText("Delete note", { ignore: "button" });
  expect(text.closest("[aria-hidden='true']")).not.toBeNull();
  // The name comes from the button alone, not twice.
  expect(screen.getAllByRole("button", { name: "Delete note" })).toHaveLength(
    1,
  );
  expect(await axeViolations()).toEqual([]);
});
