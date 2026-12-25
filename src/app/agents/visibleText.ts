/** A piece of untrusted text: either shown as it is, or a character that would not show
 *  or would turn the reading direction, named by its code instead (M5-019, T13). */
export type Piece = { text: string; code?: undefined } | { code: string };

/** Characters that show nothing, break lines by themselves or turn the reading
 *  direction, so a line could look like another (Trojan Source). A tab stays. */
function hides(code: number): boolean {
  return (
    (code < 0x20 && code !== 0x09) ||
    (code >= 0x7f && code <= 0x9f) ||
    code === 0x061c ||
    (code >= 0x200b && code <= 0x200f) ||
    (code >= 0x2028 && code <= 0x202e) ||
    (code >= 0x2060 && code <= 0x2069) ||
    code === 0xfeff
  );
}

export function visiblePieces(text: string): Piece[] {
  const pieces: Piece[] = [];
  let plain = "";
  for (const char of text) {
    const code = char.codePointAt(0) ?? 0;
    if (!hides(code)) {
      plain += char;
      continue;
    }
    if (plain !== "") {
      pieces.push({ text: plain });
      plain = "";
    }
    pieces.push({
      code: `U+${code.toString(16).toUpperCase().padStart(4, "0")}`,
    });
  }
  if (plain !== "" || pieces.length === 0) {
    pieces.push({ text: plain });
  }
  return pieces;
}
