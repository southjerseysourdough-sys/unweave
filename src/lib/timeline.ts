// Which part of the song the lanes show.
import { create } from "zustand";
import { now, usePlayer } from "./player.ts";
import { clampView, fit, isZoomed, reveal, type View, zoomAt } from "./view.ts";

export const useTimeline = create<{ song: string | null; view: View }>()(() => ({ song: null, view: fit(1) }));
const { getState: get, setState: set } = useTimeline;

usePlayer.subscribe((after, before) => {
  if (after.song !== before.song || after.duration !== before.duration) {
    set({ song: after.song, view: fit(after.duration || 1) });
  }
});

const duration = () => usePlayer.getState().duration;

export const zoom = (factor: number, anchor = now()) => set((s) => ({ view: zoomAt(s.view, factor, anchor, duration()) }));
export const fitAll = () => set({ view: fit(duration() || 1) });
export const pan = (seconds: number) =>
  set((s) => ({ view: clampView({ ...s.view, start: s.view.start + seconds }, duration()) }));

/** Turns the page when the playhead reaches the edge. */
export function follow(seconds: number) {
  const { view } = get();
  if (!isZoomed(view, duration())) return;
  const next = reveal(view, seconds, duration());
  if (next !== view) set({ view: next });
}
