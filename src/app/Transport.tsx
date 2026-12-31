// Everything for playing, in one bar above the waveforms. Play is the brightest thing in it.
import { Pause, Play, Repeat, RotateCcw, SkipBack, Square, Volume2, VolumeX, X } from "lucide-react";
import { type MouseEvent, useEffect, useRef } from "react";
import { Button } from "@/components/ui/button";
import { NoiseTexture } from "@/components/ui/noise-texture";
import { Slider } from "@/components/ui/slider";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { formatTime } from "@/lib/display";
import { t } from "@/lib/i18n";
import { clearLoop, compare, onPosition, resetMix, seek, stop, toggle, toggleLoop, usePlayer } from "@/lib/player";
import { useSettings } from "@/lib/settings";
import { cn } from "@/lib/utils";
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
    <p aria-label={t("player.position")} className="font-mono text-[15px] whitespace-nowrap tabular-nums" role="timer">
      <span className="text-[26px] leading-8 font-medium" ref={ref} />
      <span className="text-muted-foreground max-[1279px]:hidden"> / {formatTime(duration, 0)}</span>
    </p>
  );
}

/** Leaves the keyboard where it was, so that Space still plays after a click here. */
const keepFocus = (event: MouseEvent) => event.preventDefault();

export function Transport() {
  const { playing, original, loop, silent, song, controls } = usePlayer();
  const volume = useSettings((s) => s.volume);
  const change = useSettings((s) => s.change);
  const mixed = Object.values(controls).some((c) => c && (c.solo || c.mute || c.gain !== 1));
  // With nothing to play through, pressing Play looks again.
  const off = !song;
  return (
    <div className="relative flex h-[72px] shrink-0 items-center gap-2 border-b plate px-4 max-[1110px]:gap-1.5 [&>*]:relative">
      <NoiseTexture className="absolute! opacity-(--grain)" frequency="0.002 0.9" octaves={2} slope={0.5} />
      <Tooltip>
        <TooltipTrigger
          render={
            <Button
              aria-label={playing ? t("player.pause") : t("player.play")}
              className="h-12 w-[124px] gap-2 bg-foreground text-[17px] font-semibold text-background shadow-lg hover:bg-bright! hover:text-background! max-[1110px]:w-12 [&_svg]:size-5!"
              disabled={off}
              onClick={() => void toggle()}
              variant="ghost"
            />
          }
        >
          {playing ? <Pause className="fill-current" /> : <Play className="fill-current" />}
          <span className="max-[1110px]:hidden">{playing ? t("player.pause") : t("player.play")}</span>
        </TooltipTrigger>
        <TooltipContent>
          {playing ? t("player.pause") : t("player.play")} <Keys>Space</Keys>
        </TooltipContent>
      </Tooltip>
      <IconButton
        className="size-11 [&_svg]:size-[18px]!"
        disabled={off}
        label={t("player.stopHint")}
        onClick={() => void stop()}
        onMouseDown={keepFocus}
        variant="outline"
      >
        <Square className="fill-current" />
      </IconButton>
      <IconButton
        className="size-11 [&_svg]:size-[18px]!"
        disabled={off}
        keys="Home"
        label={t("player.start")}
        onClick={() => void seek(0)}
        onMouseDown={keepFocus}
        variant="outline"
      >
        <SkipBack className="fill-current" />
      </IconButton>
      <div className="mr-auto ml-3 min-w-0">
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
              className={cn(original && "border-foreground bg-foreground! text-background! hover:bg-bright!")}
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
          <Repeat className="max-[1279px]:hidden" /> {t("player.loop")}
        </TooltipTrigger>
        <TooltipContent>
          {t("player.loopHint")} <Keys>L</Keys>
        </TooltipContent>
      </Tooltip>
      {loop ? (
        <Button aria-label={t("player.clearLoop")} className="max-[1279px]:px-2" onClick={clearLoop} title={t("player.clearLoop")} variant="outline">
          <X /> <span className="max-[1279px]:hidden">{t("player.clearLoop")}</span>
        </Button>
      ) : null}
      <Speed />
      <span aria-hidden className="mx-1 h-6 w-px bg-border max-[1279px]:hidden" />
      {volume === 0 ? (
        <VolumeX aria-hidden className="size-4 text-muted-foreground" />
      ) : (
        <Volume2 aria-hidden className="size-4 text-muted-foreground" />
      )}
      <div className="w-24 shrink-0 max-[1110px]:w-16">
        <Slider aria-label={t("player.volume")} onValueChange={(v) => change({ volume: Number(v) })} value={volume} />
      </div>
    </div>
  );
}
