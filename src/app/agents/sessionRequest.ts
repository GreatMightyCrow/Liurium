// "Start agent…" at a task (M5-007) opens the start dialog on the Agents page with the
// task's text. Nothing is sent before the user starts it there. Only the last request
// counts.

let pending: string | null = null;

export function requestSession(text: string): void {
  pending = text;
}

/** Looking does not use it up, as React may ask twice while a page opens. */
export function sessionRequest(): string | null {
  return pending;
}

export function clearSessionRequest(): void {
  pending = null;
}
