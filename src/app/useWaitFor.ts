import { useEffect, useRef } from "react";

/** After a failed wait, for example while the app data folder is unusable. */
const RETRY_AFTER_MS = 5000;

// Calls `onChange` whenever the number Rust counts something with has changed. `wait`
// answers with that number once it differs from the one given, or after a while, so
// nothing runs while nothing changes. `wait` must stay the same function.
export function useWaitFor(
  wait: (seen: number) => Promise<number>,
  onChange: () => void,
): void {
  const latest = useRef(onChange);
  useEffect(() => {
    latest.current = onChange;
  });

  useEffect(() => {
    let current = true;
    let seen = 0;
    let retry: number | null = null;

    const round = () => {
      wait(seen).then(
        (count) => {
          if (!current) {
            return;
          }
          if (count !== seen) {
            seen = count;
            latest.current();
          }
          round();
        },
        () => {
          if (current) {
            retry = window.setTimeout(round, RETRY_AFTER_MS);
          }
        },
      );
    };
    round();
    return () => {
      current = false;
      if (retry !== null) {
        window.clearTimeout(retry);
      }
    };
  }, [wait]);
}
