import { SOURCES, threadColor } from "@/lib/stems";

/** One cord, six strands. The app icon in assets/icon.svg is the same drawing. */
export function Logo({ className }: { className?: string }) {
  return (
    <svg aria-hidden className={className} fill="none" strokeLinecap="round" viewBox="0 0 48 40">
      {SOURCES.map((id, i) => {
        const [from, to] = [17 + i * 1.2, 3.5 + i * 6.6];
        return (
          <path
            d={`M2 ${from} H13 C 25 ${from}, 25 ${to}, 37 ${to} H46`}
            key={id}
            stroke={threadColor(id)}
            strokeWidth="3"
          />
        );
      })}
      <path d="M2.5 20H13" stroke="var(--foreground)" strokeWidth="9" />
      <path d="M4 23.5 7 16.5M8.5 23.5 11.5 16.5M13 23.5 15.4 18" stroke="var(--background)" strokeWidth="1.5" />
    </svg>
  );
}
