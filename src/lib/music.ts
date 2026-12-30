// Tempo, key and beats. The names match crates/unweave-core/src/music.rs.
import type { Key, Varispeed } from "./backend.ts";

export const PLAIN: Varispeed = { speed: 1, semitones: 0 };
export const SLOWEST = 0.25;
export const FASTEST = 1.5;
/** Beats in the loop that L makes: four bars of most songs. */
const LOOP = 16;

export const isPlain = ({ speed, semitones }: Varispeed) => speed === 1 && semitones === 0;

const SHARPS = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const FLATS = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];

/** The key as charts write it, after moving it by some semitones. */
export function keyParts(key: Key, semitones = 0): { tonic: string; minor: boolean } {
  const tonic = (((key.tonic + semitones) % 12) + 12) % 12;
  const major = key.minor ? (tonic + 3) % 12 : tonic;
  const flat = [1, 3, 5, 8, 10].includes(major) || (key.minor && major === 6);
  return { tonic: ((flat ? FLATS : SHARPS)[tonic] ?? "").replace("#", "♯").replace(/b$/, "♭"), minor: key.minor };
}

/** 104, or 93.4 when that's what it is. */
export const bpmText = (bpm: number) => String(Math.round(bpm * 10) / 10);

/** The number of the beat nearest to a moment. */
function nearest(beats: number[], seconds: number): number {
  let [low, high] = [0, beats.length - 1];
  while (low < high) {
    const middle = (low + high) >> 1;
    if ((beats[middle] ?? 0) < seconds) low = middle + 1;
    else high = middle;
  }
  return low > 0 && seconds - (beats[low - 1] ?? 0) < (beats[low] ?? 0) - seconds ? low - 1 : low;
}

/** The nearest beat. Where there are no beats, such as in a long intro, it's the same moment. */
export function snap(beats: number[], seconds: number): number {
  const beat = beats[nearest(beats, seconds)];
  return beat !== undefined && Math.abs(beat - seconds) < 1 ? beat : seconds;
}

/** Both edges on beats, and at least one beat apart. */
export function snapRange<T extends { start: number; end: number }>(beats: number[], range: T): T {
  const start = snap(beats, range.start);
  const end = snap(beats, range.end);
  if (end - start > 0.05) return { ...range, start, end };
  const next = beats.find((beat) => beat > start + 0.05);
  return next !== undefined && next - start < 2 ? { ...range, start, end: next } : range;
}

/** Four bars from the beat nearest to a moment, or null when there aren't that many beats. */
export function bars(beats: number[], seconds: number): { start: number; end: number } | null {
  const from = nearest(beats, seconds);
  const [start, end] = [beats[from], beats[from + LOOP]];
  return start !== undefined && end !== undefined && Math.abs(start - seconds) < 2 ? { start, end } : null;
}
