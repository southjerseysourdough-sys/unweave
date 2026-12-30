// Slower, faster, higher or lower, for playing along. The stems themselves never change.
import { Popover } from "@base-ui/react/popover";
import { Gauge, Minus, Plus, RotateCcw } from "lucide-react";
import type { ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Slider } from "@/components/ui/slider";
import type { Music } from "@/lib/backend";
import { t } from "@/lib/i18n";
import { bpmText, FASTEST, isPlain, keyParts, PLAIN, SLOWEST } from "@/lib/music";
import { higher, usePlayer, vary } from "@/lib/player";
import { retime, useSelected } from "@/lib/songs";
import { cn } from "@/lib/utils";
import { Keys } from "./IconButton";

export function keyText(music: Music | null, semitones = 0): string | null {
  if (!music?.key) return null;
  const { tonic, minor } = keyParts(music.key, semitones);
  return t(minor ? "music.minor" : "music.major", { tonic });
}

const signed = (semitones: number) => (semitones > 0 ? `+${semitones}` : `−${-semitones}`);

function Row({ label, value, children }: { label: string; value: ReactNode; children: ReactNode }) {
  return (
    <div>
      <div className="mb-2 flex items-baseline justify-between gap-3">
        <span>{label}</span>
        <span className="font-mono text-xs text-muted-foreground tabular-nums">{value}</span>
      </div>
      {children}
    </div>
  );
}

export function Speed() {
  const how = usePlayer((s) => s.how);
  const song = useSelected();
  const music = song?.music ?? null;
  const { speed, semitones } = how;
  const plain = isPlain(how);
  const percent = Math.round(speed * 100);
  const short = [speed === 1 ? "" : `${percent}%`, semitones === 0 ? "" : signed(semitones)].filter(Boolean).join(" ");
  const tempo = music?.bpm ? t("music.bpm", { bpm: bpmText(music.bpm * speed) }) : null;
  const key = keyText(music, semitones);
  return (
    <Popover.Root>
      <Popover.Trigger
        render={
          <Button
            aria-label={plain ? t("vary.label") : `${t("vary.label")}: ${short}`}
            className={cn("tabular-nums", !plain && "border-foreground! text-foreground")}
            disabled={!song || !usePlayer.getState().song}
            title={t("vary.label")}
            variant="outline"
          />
        }
      >
        <Gauge className="max-[1060px]:hidden" /> {plain ? t("vary.short") : short}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner align="end" className="isolate z-40" side="bottom" sideOffset={12}>
          <Popover.Popup
            className="flex w-80 origin-(--transform-origin) flex-col gap-5 rounded-xl border bg-popover p-4 shadow-xl outline-none data-open:animate-in data-open:fade-in-0 data-closed:animate-out data-closed:fade-out-0"
            data-keys
          >
            <Row label={t("vary.speed")} value={[`${percent}%`, tempo].filter(Boolean).join(" · ")}>
              <Slider
                aria-label={t("vary.speed")}
                max={FASTEST * 100}
                min={SLOWEST * 100}
                onDoubleClick={() => vary({ speed: 1 })}
                onValueChange={(v) => vary({ speed: Number(v) / 100 })}
                step={5}
                value={percent}
              />
            </Row>
            <Row
              label={t("vary.key")}
              value={[semitones === 0 ? t("vary.asIs") : t("vary.semitones", { count: signed(semitones) }), key]
                .filter(Boolean)
                .join(" · ")}
            >
              <div className="flex gap-2">
                <Button className="flex-1" disabled={semitones <= -12} onClick={() => higher(-1)} variant="outline">
                  <Minus /> {t("vary.lower")}
                </Button>
                <Button className="flex-1" disabled={semitones >= 12} onClick={() => higher(1)} variant="outline">
                  <Plus /> {t("vary.higher")}
                </Button>
              </div>
            </Row>
            {song && music?.bpm ? (
              <div className="flex items-center justify-between gap-3 border-t pt-4">
                <span className="text-xs leading-snug text-muted-foreground">
                  {t("vary.count", { bpm: bpmText(music.bpm) })}
                </span>
                <div className="flex shrink-0 gap-1.5">
                  <Button
                    aria-label={t("vary.half")}
                    disabled={music.bpm < 60}
                    onClick={() => void retime(song.id, false)}
                    size="sm"
                    title={t("vary.half")}
                    variant="outline"
                  >
                    ÷2
                  </Button>
                  <Button
                    aria-label={t("vary.double")}
                    disabled={music.bpm > 150}
                    onClick={() => void retime(song.id, true)}
                    size="sm"
                    title={t("vary.double")}
                    variant="outline"
                  >
                    ×2
                  </Button>
                </div>
              </div>
            ) : null}
            <div className="-mt-1 flex items-center justify-between gap-3">
              <span className="text-xs leading-snug text-muted-foreground">{t("vary.hint")}</span>
              <Button disabled={plain} onClick={() => vary(PLAIN)} size="sm" title={t("vary.reset")} variant="ghost">
                <RotateCcw /> {t("vary.resetShort")} <Keys>\</Keys>
              </Button>
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
