import { t } from "@/lib/i18n";
import { isRunning, type Song, useSongs } from "@/lib/songs";
import StatusMark from "@/vendor/react-bits/StatusMark";

export function phaseText(song: Song, installed: boolean): string {
  switch (song.phase) {
    case "waiting":
      return installed ? t("phase.waiting") : t("phase.needsModel");
    case "working":
      return song.progress > 0 || song.quick?.ready
        ? `${t("phase.working")} ${Math.floor(song.progress * 100)}%`
        : t("phase.quick");
    case "done":
      return song.saving ? t("save.saving") : song.saved ? t("phase.saved") : t("phase.done");
    default:
      return t(`phase.${song.phase}`);
  }
}

/** A mark and words, so that it never depends on colour. */
export function Status({ song }: { song: Song }) {
  const installed = useSongs((s) => s.model?.installed ?? true);
  const mark = isRunning(song) ? "running" : song.phase === "waiting" ? "idle" : song.phase;
  return (
    <span className="flex shrink-0 items-center gap-1.5 text-muted-foreground">
      <StatusMark
        color="var(--foreground)"
        doneColor="var(--guitar)"
        errorColor="var(--destructive)"
        progress={song.phase === "working" && song.progress > 0 ? song.progress : undefined}
        size={15}
        status={mark as "running"}
      />
      <span className="tabular-nums">{phaseText(song, installed)}</span>
    </span>
  );
}
