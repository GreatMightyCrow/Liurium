// Mentions while writing (M5-020): `@` and an agent's name as the Agents page shows it.
// Rust finds them in the same way (`meeting::mention`): case does not count, and an `@`
// right after a letter or digit, as in an address, mentions nobody.

/** Longest name Rust keeps for an agent. */
const MOST = 60;

/** What is typed after an `@` up to `caret`: where the `@` is, and the text after it. */
export interface Typing {
  start: number;
  typed: string;
}

export function typingAt(text: string, caret: number): Typing | null {
  const before = text.slice(0, caret);
  const start = before.lastIndexOf("@");
  if (start < 0) {
    return null;
  }
  const sign = before.slice(Math.max(0, start - 1), start);
  if (/[\p{L}\p{N}]/u.test(sign)) {
    return null;
  }
  const typed = before.slice(start + 1);
  if (typed.length > MOST || typed.includes("\n")) {
    return null;
  }
  return { start, typed };
}

/** The names that begin with what was typed, in their order. */
export function suggestions(
  names: readonly string[],
  typed: string,
): readonly string[] {
  const wanted = typed.toLowerCase();
  return names.filter((name) => name.toLowerCase().startsWith(wanted));
}

/** The text with the mention in place of what was typed, and where the caret goes. */
export function mention(
  text: string,
  caret: number,
  { start }: Typing,
  name: string,
): { text: string; caret: number } {
  const after = text.slice(caret);
  // One space after it, unless one follows already.
  const put = /^\s/.test(after) ? `@${name}` : `@${name} `;
  return {
    text: text.slice(0, start) + put + after,
    caret: start + put.length,
  };
}
