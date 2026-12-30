// Waveforms that fill in while a song is separated. Kept as bytes, and changed in place.
import type { Stretch } from "./backend.ts";

export type Waves = {
  perSecond: number;
  original: Uint8Array;
  lanes: Map<string, Uint8Array>;
};

export function newWaves(peaks: number[], perSecond: number): Waves {
  return { perSecond, original: Uint8Array.from(peaks), lanes: new Map() };
}

/** Adds a stretch. Where two meet inside one peak, the larger wins. */
export function merge(waves: Waves, { from, lanes }: Stretch, fresh = false) {
  for (const [key, peaks] of Object.entries(lanes)) {
    let lane = waves.lanes.get(key);
    if (!lane) {
      lane = new Uint8Array(waves.original.length);
      waves.lanes.set(key, lane);
    }
    for (let i = 0; i < peaks.length; i++) {
      const at = from + i;
      if (at >= lane.length) break;
      // The full song replaces what Quick Listen drew, but shares its first peak with the
      // stretch before it.
      const keep = !fresh || i === 0 ? (lane[at] ?? 0) : 0;
      lane[at] = Math.max(keep, peaks[i] ?? 0);
    }
  }
}
