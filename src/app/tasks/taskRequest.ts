// A task chosen outside the Tasks page (the dashboard, M4-006) opens in the board's
// side panel once the page has loaded its board. Only the last request counts.

let pending: string | null = null;

export function requestTask(id: string): void {
  pending = id;
}

/** The task asked for since the last call, once. */
export function takeTaskRequest(): string | null {
  const id = pending;
  pending = null;
  return id;
}
