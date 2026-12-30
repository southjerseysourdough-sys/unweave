import { Maximize2, Pause, Play, Repeat, RotateCcw, SkipBack, Volume2, VolumeX, ZoomIn, ZoomOut } from "lucide-react";
import { useEffect, useRef } from "react";
import { Button } from "@/components/ui/button";
import { NoiseTexture } from "@/components/ui/noise-texture";
import { Slider } from "@/components/ui/slider";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { formatTime } from "@/lib/display";
import { t } from "@/lib/i18n";
import { compare, onPosition, resetMix, seek, toggle, toggleLoop, usePlayer } from "@/lib/player";
import { useSettings } from "@/lib/settings";
import { fitAll, useTimeline, zoom } from "@/lib/timeline";
import { cn } from "@/lib/utils";
import { isZoomed } from "@/lib/view";
import { IconButton, Keys } from "./IconButton";
import { Speed } from "./Speed";

function Clock() {
  const ref = useRef<HTMLSpanElement>(null);
  const duration = usePlayer((s) => s.duration);
  useEffect(
    () =>
      onPosition((seconds) => {
        if (ref.current) ref.current.textContent = formatTime(seconds);
      }),
    [],
  );
  return (
    <p aria-label={t("player.position")} className="font-mono text-[13px] whitespace-nowrap tabular-nums" role="timer">
      <span className="text-[17px]" ref={ref} />
      <span className="text-muted-foreground"> / {formatTime(duration, 0)}</span>
    </p>
  );
}

export function Dock() {
  const { playing, original, loop, silent, song, controls, duration } = usePlayer();
  const volume = useSettings((s) => s.volume);
  const change = useSettings((s) => s.change);
  const zoomed = useTimeline((s) => isZoomed(s.view, duration));
  const mixed = Object.values(controls).some((c) => c && (c.solo || c.mute || c.gain !== 1));
  // With nothing to play through, pressing Play looks again.
  const off = !song;
  return (
    <footer className="relative flex h-16 shrink-0 items-center gap-2 border-t plate px-4 [&>*]:relative">
      <NoiseTexture className="absolute! opacity-15" frequency="0.002 0.9" octaves={2} slope={0.5} />
      <IconButton keys="Home" label={t("player.start")} onClick={() => void seek(0)}>
        <SkipBack />
      </IconButton>
      <Tooltip>
        <TooltipTrigger
          render={
            <Button
              aria-label={playing ? t("player.pause") : t("player.play")}
              className="size-10 [&_svg]:size-[18px]!"
              disabled={off}
              onClick={() => void toggle()}
              size="icon"
            />
          }
        >
          {playing ? <Pause className="fill-current" /> : <Play className="translate-x-px fill-current" />}
        </TooltipTrigger>
        <TooltipContent>
          {playing ? t("player.pause") : t("player.play")} <Keys>Space</Keys>
        </TooltipContent>
      </Tooltip>
      <div className="mr-auto ml-2">
        {silent ? (
          <p className="max-w-64 text-xs text-warning">{t(`error.${silent}`)}</p>
        ) : (
          <Clock />
        )}
      </div>
      {mixed ? (
        <IconButton label={t("lane.reset")} onClick={resetMix}>
          <RotateCcw />
        </IconButton>
      ) : null}
      <Tooltip>
        <TooltipTrigger
          render={
            <Button
              aria-pressed={original}
              className={cn(original && "border-foreground bg-foreground! text-background! hover:bg-white!")}
              onClick={() => compare()}
              variant="outline"
            />
          }
        >
          {t("player.compare")}
        </TooltipTrigger>
        <TooltipContent>
          {t("player.compareHint")} <Keys>C</Keys>
        </TooltipContent>
      </Tooltip>
      <Tooltip>
        <TooltipTrigger
          render={
            <Button
              aria-pressed={loop?.on ?? false}
              className={cn(loop?.on && "border-foreground! text-foreground")}
              onClick={toggleLoop}
              variant="outline"
            />
          }
        >
          <Repeat className="max-[1060px]:hidden" /> {t("player.loop")}
        </TooltipTrigger>
        <TooltipContent>
          {t("player.loopHint")} <Keys>L</Keys>
        </TooltipContent>
      </Tooltip>
      <Speed />
      <span aria-hidden className="mx-1 h-6 w-px bg-border max-[1060px]:hidden" />
      <IconButton keys="−" label={t("player.zoomOut")} disabled={!zoomed} onClick={() => zoom(1.6)}>
        <ZoomOut />
      </IconButton>
      <IconButton keys="+" label={t("player.zoomIn")} onClick={() => zoom(1 / 1.6)}>
        <ZoomIn />
      </IconButton>
      <span className="max-[1060px]:hidden">
        <IconButton keys="0" label={t("player.fit")} disabled={!zoomed} onClick={fitAll}>
          <Maximize2 />
        </IconButton>
      </span>
      <span aria-hidden className="mx-1 h-6 w-px bg-border max-[1060px]:hidden" />
      {volume === 0 ? (
        <VolumeX aria-hidden className="size-4 text-muted-foreground" />
      ) : (
        <Volume2 aria-hidden className="size-4 text-muted-foreground" />
      )}
      <div className="w-24 shrink-0 max-[1060px]:w-16">
        <Slider aria-label={t("player.volume")} onValueChange={(v) => change({ volume: Number(v) })} value={volume} />
      </div>
    </footer>
  );
}
