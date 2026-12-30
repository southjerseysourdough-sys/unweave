import type { ComponentProps, ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

export function Keys({ children }: { children: ReactNode }) {
  return (
    <kbd className="rounded-sm border bg-muted px-1 font-mono text-[10px] leading-4 text-muted-foreground">
      {children}
    </kbd>
  );
}

type Props = Omit<ComponentProps<typeof Button>, "children"> & {
  label: string;
  keys?: string;
  children: ReactNode;
};

/** A button with only an icon always has a name, and says it on hover. */
export function IconButton({ label, keys, children, variant = "ghost", size = "icon-sm", ...props }: Props) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={<Button aria-label={label} size={size} variant={variant} {...props} />}
      >
        {children}
      </TooltipTrigger>
      <TooltipContent>
        {label}
        {keys ? <Keys>{keys}</Keys> : null}
      </TooltipContent>
    </Tooltip>
  );
}
