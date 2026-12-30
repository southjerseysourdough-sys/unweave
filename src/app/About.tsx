import { ChevronRight } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Skeleton } from "@/components/ui/skeleton";
import { t } from "@/lib/i18n";
import { useSongs } from "@/lib/songs";
import { version } from "../../package.json";
import { Logo } from "./Logo";

type Licenses = {
  featured: { name: string; license: string; text: string }[];
  others: { license: string; text: string; packages: string[] }[];
};

function License({ name, license, text }: { name: string; license: string; text: string }) {
  const [open, setOpen] = useState(false);
  return (
    <details className="group border-b last:border-b-0" onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary className="flex items-center gap-2 rounded-sm py-2 focus-mark [&::-webkit-details-marker]:hidden">
        <ChevronRight
          aria-hidden
          className="size-3.5 shrink-0 text-muted-foreground transition-transform group-open:rotate-90"
        />
        <span className="min-w-0 flex-1 truncate">{name}</span>
        <span className="max-w-52 truncate font-mono text-[11px] text-muted-foreground">{license}</span>
      </summary>
      {open ? (
        <pre
          className="mb-3 ml-5.5 rounded-sm bg-muted p-3 font-mono text-[11px] leading-relaxed whitespace-pre-wrap text-muted-foreground"
          data-selectable
        >
          {text}
        </pre>
      ) : null}
    </details>
  );
}

export function About({ open, onOpenChange }: { open: boolean; onOpenChange: (open: boolean) => void }) {
  const model = useSongs((s) => s.model);
  const [licenses, setLicenses] = useState<Licenses | null>(null);
  useEffect(() => {
    if (open) void import("@/generated/licenses.json").then((m) => setLicenses(m.default as Licenses));
  }, [open]);
  return (
    <Dialog onOpenChange={onOpenChange} open={open}>
      <DialogContent className="flex h-[min(680px,85vh)] flex-col gap-0 p-0 sm:max-w-2xl">
        <DialogHeader className="border-b px-6 py-5">
          <div className="flex items-center gap-3">
            <Logo className="h-7" />
            <DialogTitle className="font-display metal-text pr-1 pb-0.5 text-3xl leading-none font-bold tracking-[-0.035em]">Unweave</DialogTitle>
            <span className="mt-1.5 font-mono text-xs text-muted-foreground">{version}</span>
          </div>
          <DialogDescription>{t("tagline")}</DialogDescription>
        </DialogHeader>
        <ScrollArea className="min-h-0 flex-1">
          <div className="flex flex-col gap-7 px-6 py-5">
            <section className="flex flex-col gap-2">
              <h3 className="font-display text-lg font-semibold">{t("about.duty")}</h3>
              <p className="leading-relaxed">{t("about.dutyBody")}</p>
              <p className="leading-relaxed text-muted-foreground">{t(model?.builtIn ? "about.warrantyBuiltIn" : "about.warranty")}</p>
            </section>
            {model ? (
              <section className="flex flex-col gap-2">
                <h3 className="font-display text-lg font-semibold">{t("about.model")}</h3>
                <p className="leading-relaxed text-muted-foreground">
                  {t("about.modelBody", { title: model.title, author: model.author })}
                </p>
              </section>
            ) : null}
            <section className="flex flex-col gap-2">
              <h3 className="font-display text-lg font-semibold">{t("about.credits")}</h3>
              <p className="leading-relaxed text-muted-foreground">{t("about.creditsBody")}</p>
              {licenses ? (
                <div>
                  {licenses.featured.map((entry) => (
                    <License key={entry.name} {...entry} />
                  ))}
                  {licenses.others.map((entry) => (
                    <License
                      key={`${entry.packages[0]}:${entry.text.length}`}
                      license={entry.license}
                      name={entry.packages.join(", ")}
                      text={`${entry.packages.join("\n")}\n\n${entry.text}`}
                    />
                  ))}
                </div>
              ) : (
                <div className="flex flex-col gap-3 py-2">
                  {[0, 1, 2, 3].map((n) => (
                    <Skeleton className="h-5" key={n} />
                  ))}
                </div>
              )}
            </section>
          </div>
        </ScrollArea>
      </DialogContent>
    </Dialog>
  );
}
