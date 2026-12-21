import guardianLoop from "@/assets/guardian-loop.webp";
import guardianStill from "@/assets/guardian-still.png";

/**
 * Pantheon's mascot, the Guardian: a black silhouette (inverted on the dark
 * theme) that waves and blinks in a 3 s loop. Users who prefer reduced motion,
 * and callers passing `still`, get the first frame instead.
 */
export function GuardianMascot({
  className,
  still = false,
  decorative = false,
}: {
  className?: string;
  still?: boolean;
  /** Hide from assistive tech when it sits next to text that already names it. */
  decorative?: boolean;
}) {
  const image = (
    <img
      src={still ? guardianStill : guardianLoop}
      alt={decorative ? "" : "Pantheon"}
      aria-hidden={decorative || undefined}
      draggable={false}
      data-testid="guardian-mascot"
      className={["select-none dark:invert", className].filter(Boolean).join(" ")}
    />
  );
  if (still) return image;
  return (
    <picture className="contents">
      <source srcSet={guardianStill} media="(prefers-reduced-motion: reduce)" />
      {image}
    </picture>
  );
}
