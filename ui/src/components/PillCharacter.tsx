import { memo, useEffect, useState } from "react";

interface PillCharacterProps {
  isPlaying: boolean;
  hovered: boolean;
  paused?: boolean;
}

/**
 * Lightweight procedural SVG cat companion living inside the compact pill.
 * Blinks naturally, perks its ears on hover, and halts all timers when hidden or dimmed.
 */
export const PillCharacter = memo(function PillCharacter({
  isPlaying,
  hovered,
  paused = false,
}: PillCharacterProps) {
  const [blinking, setBlinking] = useState(false);

  useEffect(() => {
    if (paused) {
      setBlinking(false);
      return;
    }

    let outerTimer = 0;
    let innerTimer = 0;
    let disposed = false;

    const scheduleBlink = () => {
      const wait = 2600 + Math.random() * 2800;
      outerTimer = window.setTimeout(() => {
        if (disposed || document.hidden) {
          scheduleBlink();
          return;
        }
        setBlinking(true);
        innerTimer = window.setTimeout(() => {
          if (disposed) return;
          setBlinking(false);
          scheduleBlink();
        }, 140);
      }, wait);
    };

    scheduleBlink();
    return () => {
      disposed = true;
      window.clearTimeout(outerTimer);
      window.clearTimeout(innerTimer);
    };
  }, [paused]);

  return (
    <svg
      width="22"
      height="20"
      viewBox="0 0 24 22"
      className="shrink-0 transition-transform duration-200"
      style={{
        transform: hovered
          ? "translateY(-1px) scale(1.08)"
          : isPlaying
            ? "translateY(-0.5px)"
            : "none",
      }}
      aria-label="Island companion"
    >
      {/* Ears */}
      <path
        d={hovered ? "M5 9 L4 1.5 L10 5.8 Z" : "M5 9.5 L4.5 3 L10 6.2 Z"}
        fill="var(--island-text-primary)"
      />
      <path
        d={hovered ? "M19 9 L20 1.5 L14 5.8 Z" : "M19 9.5 L19.5 3 L14 6.2 Z"}
        fill="var(--island-text-primary)"
      />
      {/* Head */}
      <ellipse cx="12" cy="12.5" rx="8.2" ry="6.8" fill="var(--island-text-primary)" />
      {/* Inner ears */}
      <path
        d="M6.2 8.2 L5.8 4.8 L8.7 6.8 Z"
        fill="var(--island-accent-dynamic)"
        opacity="0.85"
      />
      <path
        d="M17.8 8.2 L18.2 4.8 L15.3 6.8 Z"
        fill="var(--island-accent-dynamic)"
        opacity="0.85"
      />
      {/* Eyes */}
      {blinking ? (
        <>
          <path
            d="M7.6 12.2 Q9.1 13.4 10.6 12.2"
            stroke="var(--island-shell)"
            strokeWidth="1.5"
            fill="none"
            strokeLinecap="round"
          />
          <path
            d="M13.4 12.2 Q14.9 13.4 16.4 12.2"
            stroke="var(--island-shell)"
            strokeWidth="1.5"
            fill="none"
            strokeLinecap="round"
          />
        </>
      ) : (
        <>
          <circle cx="9.1" cy="12" r="1.45" fill="var(--island-shell)" />
          <circle cx="14.9" cy="12" r="1.45" fill="var(--island-shell)" />
        </>
      )}
      {/* Tiny nose */}
      <polygon points="11.1,14.2 12.9,14.2 12,15.3" fill="var(--island-accent-dynamic)" />
    </svg>
  );
});
