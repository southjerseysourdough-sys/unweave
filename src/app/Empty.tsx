import { FolderPlus, Plus } from "lucide-react";
import { Button } from "@/components/ui/button";
import { HaloDropzone } from "@/components/ui/halo-dropzone";
import { t } from "@/lib/i18n";
import { pickSongFolder, pickSongs } from "./picking";

/** The cord runs across the window above this. */
export function Empty({ dragging }: { dragging: boolean }) {
  return (
    <HaloDropzone
      className="absolute inset-5"
      contentClassName="justify-end pb-[7vh]"
      hint={t("empty.hint")}
      icon={<span />}
      onActivate={() => void pickSongs()}
      state={dragging ? "dragging" : "idle"}
      title={dragging ? t("empty.dragging") : t("empty.title")}
    >
      <div className="flex flex-col items-center gap-4">
        <div className="flex gap-2">
          <Button className="h-10 px-5 text-sm" onClick={() => void pickSongs()}>
            <Plus /> {t("empty.choose")}
          </Button>
          <Button className="h-10 px-5 text-sm" onClick={() => void pickSongFolder()} variant="outline">
            <FolderPlus /> {t("empty.folder")}
          </Button>
        </div>
        <p className="font-mono text-xs text-muted-foreground">{t("empty.kinds")}</p>
      </div>
    </HaloDropzone>
  );
}
