import { backend } from "@/lib/backend";
import { t } from "@/lib/i18n";
import { addPaths, warm } from "@/lib/songs";
import { saveFolder, useSettings } from "@/lib/settings";

export const MOD = navigator.userAgent.includes("Mac") ? "⌘" : "Ctrl+";

export async function pickSongs() {
  warm();
  await addPaths(await backend.pickSongs(t("add.songs"), t("add.filter")));
}

export async function pickSongFolder() {
  warm();
  const path = await backend.pickFolder(t("add.folder"));
  if (path) await addPaths([path]);
}

export async function pickSaveFolder() {
  const path = await backend.pickFolder(t("settings.pickFolder"), saveFolder());
  if (path) useSettings.getState().change({ folder: path });
}
