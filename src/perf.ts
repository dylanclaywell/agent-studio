// Timing spans for finding what's slow on the review screen (task 52). Each span is a
// `performance.measure`, which a devtools performance trace shows on its Timings track.

/** A clock reading, to start a span from. */
export const now = () => performance.now();

/** Records a span called `name` from `start` until now; returns now, to chain spans. */
export function span(name: string, start: number): number {
  const end = now();
  // Timing must never break what it times.
  try {
    performance.measure(name, { start, end });
  } catch {
    // Without User Timing, there's simply no span.
  }
  return end;
}
