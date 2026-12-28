// How to add Liurium to the programs agents run in (ADR-0026). Liurium shows these
// lines and never writes into the programs' own settings. Checked with Claude Code
// 2.1.348 and Codex 0.167.0. The wake hook (M5-020) follows code.claude.com/docs/en/hooks:
// a `Stop` hook with `asyncRewake` wakes an idle session when it ends with code 2.

const ARGUMENT = "--agent-helper";
const WAKE_ARGUMENT = "--wake-hook";
/** Seconds; longer than the hook waits by itself (8 hours), so it ends on its own. */
const WAKE_TIMEOUT = 30000;

export interface ConnectStep {
  program: string;
  hint: string;
  /** To paste as it is. */
  text: string;
}

/** `helper` is the program's path as Windows shows it. */
export function connectSteps(helper: string): ConnectStep[] {
  // A Windows path cannot hold a double quote.
  const command = `"${helper}" ${ARGUMENT}`;
  return [
    {
      program: "Claude Code in VS Code",
      hint: "Type /mcp in the chat and choose “Add server”. Name it liurium, paste this as the command, and choose the scope “User”.",
      text: command,
    },
    {
      program: "Claude Code in a terminal",
      hint: "Run this command.",
      text: `claude mcp add --scope user liurium -- ${command}`,
    },
    {
      program: "Codex",
      hint: "For its app, its VS Code extension and the terminal: add this at the end of the file config.toml in the folder .codex of your user folder.",
      // A TOML string in double quotes escapes backslashes as JSON does.
      text: `[mcp_servers.liurium]\ncommand = ${JSON.stringify(helper)}\nargs = ["${ARGUMENT}"]`,
    },
  ];
}

/** For Claude Code only: a mention in the chat wakes the session (M5-020). Codex holds the
 *  user's messages while such a hook waits, so it has none. */
export function wakeStep(helper: string): ConnectStep {
  const hook = {
    type: "command",
    command: helper,
    args: [WAKE_ARGUMENT],
    asyncRewake: true,
    timeout: WAKE_TIMEOUT,
  };
  return {
    program: "Claude Code: wake when mentioned",
    hint: "Optional. In the file settings.json in the folder .claude of your user folder, add this inside the outermost braces, after a comma. If the file has “hooks” already, add only the “Stop” part there. Applies to sessions started afterwards.",
    text: `"hooks": ${JSON.stringify({ Stop: [{ hooks: [hook] }] }, null, 2)}`,
  };
}
