import { expect, test } from "vitest";
import { connectSteps, wakeStep } from "./connect";

const HELPER = "C:\\Program Files\\Liurium\\liurium.exe";

test("each program gets a text to paste with the helper's whole path", () => {
  const texts = connectSteps(HELPER).map((step) => step.text);
  expect(texts).toEqual([
    '"C:\\Program Files\\Liurium\\liurium.exe" --agent-helper',
    'claude mcp add --scope user liurium -- "C:\\Program Files\\Liurium\\liurium.exe" --agent-helper',
    [
      "[mcp_servers.liurium]",
      'command = "C:\\\\Program Files\\\\Liurium\\\\liurium.exe"',
      'args = ["--agent-helper"]',
    ].join("\n"),
  ]);
});

test("the wake hook for Claude Code starts the helper's program without a shell", () => {
  const step = wakeStep(HELPER);
  expect(step.program).toBe("Claude Code: wake when mentioned");
  const parsed: unknown = JSON.parse(`{${step.text}}`);
  expect(parsed).toEqual({
    hooks: {
      Stop: [
        {
          hooks: [
            {
              type: "command",
              command: HELPER,
              args: ["--wake-hook"],
              asyncRewake: true,
              timeout: 30000,
            },
          ],
        },
      ],
    },
  });
});
