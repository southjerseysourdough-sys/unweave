import { X } from "lucide-react";
import { lengthText } from "@/lib/display";
import { t } from "@/lib/i18n";
import { clearLoop, usePlayer } from "@/lib/player";
import { cn } from "@/lib/utils";

/** Beside the loop, how long it is and a way to clear it. A short loop is only a few pixels
 * wide, so without this it's easy to miss. */
export function LoopTag({ from, span, long = false }: { from: number; span: number; long?: boolean }) {
  const loop = usePlayer((s) => s.loop);
  if (!loop || loop.end < from || loop.start > from + span) return null;
  const end = (loop.end - from) / span;
  // Near the right edge there's more room inside.
  const style = end < 0.85 ? { left: `calc(${end * 100}% + 8px)` } : { right: `calc(${Math.max(0, 1 - end) * 100}% + 8px)` };
  return (
    <button
      aria-label={t("player.clearLoop")}
      className={cn(
        "absolute top-[3px] z-20 flex h-5 items-center gap-1 rounded-full px-1.5 font-mono text-[11px] whitespace-nowrap shadow-md focus-mark",
        loop.on ? "bg-foreground text-background hover:bg-bright" : "border bg-secondary text-foreground hover:bg-accent",
      )}
      onClick={(event) => {
        event.stopPropagation();
        clearLoop();
      }}
      onPointerDown={(event) => event.stopPropagation()}
      style={style}
      title={t("player.clearLoop")}
      type="button"
    >
      {long ? lengthText(loop.end - loop.start) : null}
      <X aria-hidden className="size-3" />
    </button>
  );
}
