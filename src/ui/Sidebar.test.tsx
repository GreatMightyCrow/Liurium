import { render, screen } from "@testing-library/react";
import { MessagesSquare } from "lucide-react";
import { expect, test } from "vitest";
import { Router } from "wouter";
import { memoryLocation } from "wouter/memory-location";
import { axeViolations } from "../test/axe";
import { Sidebar } from "./Sidebar";
import { TooltipProvider } from "./Tooltip";

function show(collapsed: boolean, mark?: string) {
  render(
    <TooltipProvider>
      <Router hook={memoryLocation({ path: "/" }).hook}>
        <nav>
          <Sidebar
            title="Liurium"
            items={[
              { path: "/agents", label: "Agents", icon: MessagesSquare, mark },
            ]}
            endItems={[]}
            collapsed={collapsed}
          />
        </nav>
      </Router>
    </TooltipProvider>,
  );
}

test("a mark is a dot that screen readers hear with the link's name (M5-019)", async () => {
  show(false, "a session waits for your answer");
  expect(
    screen.getByRole("link", {
      name: "Agents, a session waits for your answer",
    }),
  ).toBeDefined();
  expect(await axeViolations()).toEqual([]);
});

test("collapsed, the mark stays in the link's name", () => {
  show(true, "a session waits for your answer");
  expect(
    screen.getByRole("link", {
      name: "Agents, a session waits for your answer",
    }),
  ).toBeDefined();
});

test("without a mark there is no dot", () => {
  show(false);
  expect(screen.getByRole("link", { name: "Agents" })).toBeDefined();
});
