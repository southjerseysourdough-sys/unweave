/**
 * The visuals of Cult UI's HaloDropzone: rim blobs, moving border trail, and the
 * crossfade between its idle and success content.
 *
 * It no longer handles files. A webview's drop events don't give real paths, so
 * Tauri's do that job, and `state` says what to show.
 */
import { useEffect, useState, type ReactNode } from "react"
import { Check, Music } from "lucide-react"
import {
  AnimatePresence,
  motion,
  useMotionValue,
  useReducedMotion,
  useTransform,
} from "motion/react"

import { cn } from "@/lib/utils"

const BORDER_TRAIL_LOOP_MS = 5250

const linen = (percent: number) =>
  `color-mix(in oklch, var(--primary) ${percent}%, transparent)`

const TRAIL_AMBIENT = `linear-gradient(90deg, transparent 6%, ${linen(40)} 50%, transparent 94%)`
const TRAIL_CORE = `linear-gradient(90deg, transparent, ${linen(90)} 50%, transparent)`

const RIM = {
  primaryBg: `linear-gradient(90deg, transparent, ${linen(80)}, ${linen(40)}, transparent)`,
  secondaryBg: `linear-gradient(90deg, transparent, ${linen(55)}, transparent)`,
  tertiaryBg: `linear-gradient(90deg, transparent, ${linen(45)}, transparent)`,
  primaryLeft: ["-5%", "75%", "-5%"],
  secondaryLeft: ["65%", "10%", "65%"],
  tertiaryLeft: ["25%", "55%", "25%"],
  durationMain: 12,
  durationSec: 10,
  durationTer: 8,
}

function DropzoneCardBorderTrail({
  active,
}: {
  active: boolean
}) {
  const progress = useMotionValue(0)
  const offsetDistance = useTransform(progress, (v: number) => {
    const wrapped = ((v % 100) + 100) % 100
    return `${wrapped}%`
  })

  useEffect(() => {
    if (!active) {
      return
    }
    let rafId = 0
    let last = performance.now()
    const tick = (now: number) => {
      const dt = now - last
      last = now
      const next = progress.get() + (dt / BORDER_TRAIL_LOOP_MS) * 100
      progress.set(((next % 100) + 100) % 100)
      rafId = requestAnimationFrame(tick)
    }
    rafId = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(rafId)
  }, [active, progress])

  const pathCornerRadiusPx = 14
  const trailLengthPx = 184
  const trailThicknessPx = 32

  const trailBox = {
    height: trailThicknessPx,
    offsetPath: `rect(0 auto auto 0 round ${pathCornerRadiusPx}px)`,
    width: trailLengthPx,
  } as const

  return (
    <div
      className={cn(
        "pointer-events-none absolute inset-0 rounded-[inherit] border border-transparent [mask-clip:padding-box,border-box] [mask-composite:intersect] [mask-image:linear-gradient(transparent,transparent),linear-gradient(#000,#000)]",
        active ? "visible opacity-100" : "invisible opacity-0"
      )}
    >
      <motion.div
        className="absolute"
        style={{
          ...trailBox,
          filter: "blur(12px)",
          offsetDistance,
        }}
      >
        <div
          className="size-full rounded-[999px]"
          style={{
            background: TRAIL_AMBIENT,
          }}
        />
      </motion.div>
      <motion.div
        className="absolute"
        style={{
          ...trailBox,
          filter: "blur(4px)",
          offsetDistance,
        }}
      >
        <div
          className="size-full rounded-[999px]"
          style={{
            background: TRAIL_CORE,
          }}
        />
      </motion.div>
    </div>
  )
}

function DropzoneCardRimBlobs({
  emphasis,
  reduceMotion,
}: {
  emphasis: boolean
  reduceMotion: boolean
}) {
  return (
    <div className="pointer-events-none absolute inset-0 z-0 overflow-hidden rounded-2xl">
      <motion.div
        animate={{
          opacity: emphasis ? 0.85 : 0.22,
        }}
        className="absolute inset-x-0 bottom-0 h-[58%]"
        transition={{ duration: 0.25, ease: "easeOut" }}
      >
        <motion.div
          animate={{
            left: RIM.primaryLeft,
          }}
          className="-bottom-10 absolute h-32 w-88 blur-2xl"
          style={{
            background: RIM.primaryBg,
          }}
          transition={{
            duration: reduceMotion ? 0.01 : RIM.durationMain,
            repeat: reduceMotion ? 0 : Number.POSITIVE_INFINITY,
            ease: "easeInOut",
          }}
        />
        <motion.div
          animate={{
            left: RIM.secondaryLeft,
          }}
          className="-bottom-7 absolute h-24 w-52 blur-2xl"
          style={{
            background: RIM.secondaryBg,
          }}
          transition={{
            duration: reduceMotion ? 0.01 : RIM.durationSec,
            repeat: reduceMotion ? 0 : Number.POSITIVE_INFINITY,
            ease: "easeInOut",
          }}
        />
        <motion.div
          animate={{
            left: RIM.tertiaryLeft,
          }}
          className="-bottom-5 absolute h-20 w-44 blur-xl"
          style={{
            background: RIM.tertiaryBg,
          }}
          transition={{
            duration: reduceMotion ? 0.01 : RIM.durationTer,
            repeat: reduceMotion ? 0 : Number.POSITIVE_INFINITY,
            ease: "easeInOut",
          }}
        />
      </motion.div>
    </div>
  )
}

const CROSSFADE_SEC = 0.2

const crossfade = (reduceMotion: boolean) => ({
  exit: {
    opacity: reduceMotion ? 1 : 0,
    scale: reduceMotion ? 1 : 0.96,
    y: reduceMotion ? 0 : 2,
  },
  initial: {
    opacity: reduceMotion ? 1 : 0,
    scale: reduceMotion ? 1 : 0.96,
    y: reduceMotion ? 0 : -2,
  },
})

const crossfadeTransition = (reduceMotion: boolean) => ({
  duration: reduceMotion ? 0 : CROSSFADE_SEC,
  ease: "easeOut" as const,
})

export interface HaloDropzoneProps {
  className?: string
  state?: "idle" | "dragging" | "success"
  /** Called on a click, or on Enter or Space. */
  onActivate?: () => void
  title: string
  hint?: string | null
  successLabel?: string
  icon?: ReactNode
  /** Where the text sits. */
  contentClassName?: string
  /** Shown under the text. Clicks here don't count as clicks on the drop area. */
  children?: ReactNode
}

export function HaloDropzone({
  className,
  state = "idle",
  onActivate,
  title,
  hint = null,
  successLabel = "Added",
  icon,
  contentClassName,
  children,
}: HaloDropzoneProps) {
  const reduceMotion = useReducedMotion() ?? false
  const [isHovered, setIsHovered] = useState(false)
  const [isFocused, setIsFocused] = useState(false)
  const cf = crossfade(reduceMotion)
  const cfTransition = crossfadeTransition(reduceMotion)
  const isDragging = state === "dragging"
  const emphasis = isDragging || state === "success"

  return (
    <div
      className={cn("relative flex rounded-2xl p-px", className)}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
    >
      <DropzoneCardRimBlobs emphasis={emphasis} reduceMotion={reduceMotion} />
      <div
        className={cn(
          "relative z-0 flex flex-1 flex-col items-center justify-center rounded-[13px] border border-dashed px-6 py-8 transition-colors",
          isDragging ? "border-primary" : "border-input/60",
          contentClassName
        )}
      >
        {onActivate ? (
          <button
            aria-label={title}
            className="absolute inset-0 rounded-[inherit] focus-mark"
            onBlur={() => setIsFocused(false)}
            onClick={onActivate}
            onFocus={(e) => setIsFocused(e.currentTarget.matches(":focus-visible"))}
            type="button"
          />
        ) : null}
        <AnimatePresence initial={false} mode="wait">
          {state === "success" ? (
            <motion.div
              animate={{ opacity: 1, scale: 1, y: 0 }}
              className="pointer-events-none relative flex items-center gap-3"
              exit={cf.exit}
              initial={cf.initial}
              key="success"
              transition={cfTransition}
            >
              <span className="flex size-9 items-center justify-center rounded-full bg-primary text-primary-foreground">
                <Check aria-hidden className="size-[18px]" strokeWidth={2.25} />
              </span>
              <span className="text-sm font-medium">{successLabel}</span>
            </motion.div>
          ) : (
            <motion.div
              animate={{ opacity: 1, scale: 1, y: 0 }}
              className="pointer-events-none relative flex flex-col items-center gap-4 text-center"
              exit={cf.exit}
              initial={cf.initial}
              key="idle"
              transition={cfTransition}
            >
              <motion.span
                animate={{ y: isDragging && !reduceMotion ? -6 : 0 }}
                aria-hidden
                transition={cfTransition}
              >
                {icon ?? <Music className="size-8 text-muted-foreground" strokeWidth={1.5} />}
              </motion.span>
              <span className="font-display metal-text px-2 pb-2 text-[clamp(44px,4.2vw,76px)] leading-[0.95] font-bold tracking-[-0.035em] text-balance">
                {title}
              </span>
              {hint ? <span className="max-w-xl text-[15px] leading-6 text-balance text-muted-foreground">{hint}</span> : null}
              {children ? <div className="pointer-events-auto mt-2">{children}</div> : null}
            </motion.div>
          )}
        </AnimatePresence>
      </div>
      {reduceMotion ? null : (
        <div className="pointer-events-none absolute inset-0 z-10 rounded-2xl">
          <DropzoneCardBorderTrail active={isHovered || isFocused || isDragging} />
        </div>
      )}
    </div>
  )
}
