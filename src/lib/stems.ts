// The lanes each layout shows. Matches crates/unweave-core/src/stems.rs.
export type Layout = "two" | "four" | "six";
export type Source = "vocals" | "drums" | "bass" | "guitar" | "piano" | "other";
export type StemId = Source | "instrumental";

export type Lane = {
  id: StemId;
  /** What it adds up, which is also the name of its waveform. */
  key: string;
  sources: Source[];
};

export const SOURCES: Source[] = ["vocals", "drums", "bass", "guitar", "piano", "other"];

const lane = (id: StemId, sources: Source[] = [id as Source]): Lane => ({ id, sources, key: sources.join("+") });

export const LANES: Record<Layout, Lane[]> = {
  two: [lane("vocals"), lane("instrumental", ["drums", "bass", "guitar", "piano", "other"])],
  four: [lane("vocals"), lane("drums"), lane("bass"), lane("other", ["guitar", "piano", "other"])],
  six: SOURCES.map((id) => lane(id)),
};

export const COUNTS: Record<Layout, number> = { two: 2, four: 4, six: 6 };
export const threadColor = (id: StemId) => `var(--${id})`;
