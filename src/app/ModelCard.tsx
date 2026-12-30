import { Download, FileCheck2, Square } from "lucide-react";
import type { ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { HaloProgress } from "@/components/ui/halo-progress";
import { formatSize } from "@/lib/display";
import { failureText, t } from "@/lib/i18n";
import { backend } from "@/lib/backend";
import { downloadModel, importModel, modelSize, useSongs } from "@/lib/songs";

function Fact({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div className="flex gap-3">
      <dt className="w-16 shrink-0 text-muted-foreground">{name}</dt>
      <dd className="min-w-0" data-selectable>
        {children}
      </dd>
    </div>
  );
}

/** Nothing is downloaded until someone has seen the size and the source, and said so. */
export function ModelCard() {
  const model = useSongs((s) => s.model);
  const { have, state, failure } = useSongs((s) => s.download);
  const waiting = useSongs((s) => s.songs.filter((song) => song.phase === "waiting").length);
  if (!model) return null;
  const size = modelSize(model);
  const total = model.file.size;
  const checking = state === "importing" || (state === "loading" && have >= total);
  return (
    <section className="w-full max-w-[560px] rounded-2xl border bg-popover p-7 shadow-2xl">
      <h2 className="font-display text-[27px] leading-8 font-semibold tracking-[-0.025em]">
        {state === "idle" ? t("model.title") : state === "importing" ? t("model.importing") : t("model.downloading")}
      </h2>
      {state === "idle" ? (
        <>
          <p className="mt-2 text-[14px] leading-relaxed text-muted-foreground">{t("model.body", { size })}</p>
          {failure ? (
            <p className="mt-3 rounded-lg bg-destructive/10 px-3 py-2 text-destructive" role="alert">
              {failureText(failure)}
            </p>
          ) : null}
          <div className="mt-5 flex items-center gap-2">
            <Button className="h-10 px-5 text-sm" onClick={() => void downloadModel()}>
              <Download />
              {have > 0 ? t("model.resume") : t("model.download", { size })}
            </Button>
            <Button className="h-10 px-5 text-sm" onClick={() => void importModel()} variant="outline">
              <FileCheck2 />
              {t("model.import")}
            </Button>
          </div>
          <p className="mt-3 min-h-4 text-xs text-muted-foreground">
            {have > 0 ? t("model.kept", { have: formatSize(have), size }) : null}{" "}
            {waiting > 0 ? t("model.waiting", { count: waiting }) : null}
          </p>
          <dl className="mt-5 flex flex-col gap-1.5 border-t pt-5 text-xs leading-relaxed">
            <Fact name={t("model.from")}>{model.file.url.split("/").slice(2, 5).join("/")}</Fact>
            <Fact name={t("model.author")}>{model.author}</Fact>
            <Fact name={t("model.license")}>{model.license}</Fact>
          </dl>
        </>
      ) : (
        <div className="mt-6">
          <HaloProgress
            aria-label={t("model.downloading")}
            value={checking ? null : (have / total) * 100}
          />
          <div className="mt-3 flex h-8 items-center justify-between">
            <span className="font-mono text-[13px] text-muted-foreground tabular-nums">
              {checking ? t("model.checking") : t("model.progress", { have: formatSize(have), size })}
            </span>
            {state === "loading" && !checking ? (
              <Button onClick={() => void backend.cancel("download")} variant="outline">
                <Square className="size-3! fill-current" />
                {t("model.stop")}
              </Button>
            ) : null}
          </div>
        </div>
      )}
    </section>
  );
}
