import { type LayoutRequest, runLayout } from "./layout";

// The graph's layout off the page's thread (ADR-0023): a big project takes
// seconds, which would freeze the window. Loaded from its own file, which the
// CSP allows under `script-src 'self'`; a `blob:` worker would be refused.
self.onmessage = (event: MessageEvent<LayoutRequest>) => {
  const positions = runLayout(event.data);
  self.postMessage(positions, { transfer: [positions.buffer] });
};
