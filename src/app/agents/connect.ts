// How to add Liurium to the programs agents run in (ADR-0026). Liurium shows these
// lines and never writes into the programs' own settings. Checked with Claude Code
// 2.1.348 and Codex 0.167.0.

const ARGUMENT = "--agent-helper";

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
