import { Cpu, FolderPlus, Gpu, Info, Keyboard, Settings2, TriangleAlert } from "lucide-react";
import { NoiseTexture } from "@/components/ui/noise-texture";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { t } from "@/lib/i18n";
import { useSongs } from "@/lib/songs";
import { cn } from "@/lib/utils";
import { IconButton } from "./IconButton";
import { Logo } from "./Logo";
import { MOD, pickSongFolder } from "./picking";

export type Panel = "settings" | "keys" | "about";

/** Which part of the computer does the work, and why if it isn't the one asked for. */
function DeviceChip() {
  const running = useSongs((s) => s.running);
  if (!running) return null;
  const { device, fallback } = running;
  const cpu = device === "cpu";
  const Icon = fallback ? TriangleAlert : cpu ? Cpu : Gpu;
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <button
            className={cn(
              "mr-1.5 flex h-7 cursor-default items-center gap-1.5 rounded-full border px-2.5 text-xs text-muted-foreground focus-mark",
              fallback && "border-warning/50 text-warning",
            )}
            type="button"
          />
        }
      >
        <Icon aria-hidden className="size-3.5" />
        {cpu ? t("device.cpu") : t("device.gpu")}
      </TooltipTrigger>
      <TooltipContent className="block">
        {fallback ? t("device.fell") : cpu ? t("device.onCpu") : t("device.onGpu")}
        {fallback ? <span className="mt-1 block text-muted-foreground">{t("device.why", { reason: fallback })}</span> : null}
      </TooltipContent>
    </Tooltip>
  );
}

export function TopBar({ empty, onPanel }: { empty: boolean; onPanel: (panel: Panel) => void }) {
  return (
    <header className="relative z-20 flex h-12 shrink-0 items-center gap-2 border-b plate pr-3 pl-4">
      <NoiseTexture className="opacity-(--grain)" frequency="0.002 0.9" octaves={2} slope={0.5} />
      <Logo className="relative h-[22px]" />
      <h1 className="metal-text relative pr-0.5 pb-px font-display text-[20px] leading-none font-bold tracking-[-0.03em]">Unweave</h1>
      <div className="relative ml-auto flex items-center gap-1">
        <DeviceChip />
        {empty ? null : (
          <IconButton keys={`${MOD}Shift+O`} label={t("add.folder")} onClick={() => void pickSongFolder()}>
            <FolderPlus />
          </IconButton>
        )}
        <IconButton keys="?" label={t("action.keys")} onClick={() => onPanel("keys")}>
          <Keyboard />
        </IconButton>
        <IconButton keys={`${MOD},`} label={t("action.settings")} onClick={() => onPanel("settings")}>
          <Settings2 />
        </IconButton>
        <IconButton label={t("about.title")} onClick={() => onPanel("about")}>
          <Info />
        </IconButton>
      </div>
    </header>
  );
}
