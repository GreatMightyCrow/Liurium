// A node chosen outside the Graph page (the local graph beside a note, M5-002) is
// selected once the page has loaded its graph. Only the last request counts.

let pending: string | null = null;

export function requestGraphNode(key: string): void {
  pending = key;
}

/** The node asked for since the last call, once. */
export function takeGraphRequest(): string | null {
  const key = pending;
  pending = null;
  return key;
}
