import { AudioLines, Drum, Guitar, type LucideProps, MicVocal, Music, Piano, Speaker } from "lucide-react";
import type { StemId } from "@/lib/stems";

const ICONS = {
  vocals: MicVocal,
  drums: Drum,
  bass: Speaker,
  guitar: Guitar,
  piano: Piano,
  other: AudioLines,
  instrumental: Music,
};

export function StemIcon({ id, ...props }: LucideProps & { id: StemId }) {
  const Icon = ICONS[id];
  return <Icon aria-hidden {...props} />;
}
