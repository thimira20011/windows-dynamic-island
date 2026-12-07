import { BatteryCharging, BatteryMedium, Disc3 } from "lucide-react";
import type { CharacterStyle, MediaSnapshot, SystemTelemetry } from "../types";
import { PillCharacter } from "./PillCharacter";

interface CompactPillProps {
  media: MediaSnapshot;
  telemetry: SystemTelemetry;
  character: CharacterStyle;
  accentHex: string;
  hovered: boolean;
}

export function CompactPill({
  media,
  telemetry,
  character,
  accentHex,
  hovered,
}: CompactPillProps) {
  const isPlaying = media.status === "playing";
  const hasMedia = isPlaying && (media.title.length > 0 || media.artist.length > 0);

  if (hasMedia) {
    return (
      <div className="flex h-full w-full items-center justify-between gap-2.5 px-3.5">
        <div className="flex min-w-0 items-center gap-2">
          {media.artworkDataUrl ? (
            <img
              src={media.artworkDataUrl}
              alt=""
              className="h-5 w-5 shrink-0 rounded-[5px] object-cover ring-1 ring-white/15"
            />
          ) : (
            <div
              className="flex h-5 w-5 shrink-0 items-center justify-center rounded-[5px]"
              style={{ backgroundColor: `${accentHex}28`, color: accentHex }}
            >
              <Disc3 className="h-3.5 w-3.5" strokeWidth={2} />
            </div>
          )}
          <span className="truncate text-[12px] font-semibold tracking-[-0.01em] text-[var(--island-text-primary)]">
            {media.title || media.artist}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-2">
          <span className="font-mono-tabular text-[11px] text-[var(--island-text-secondary)]">
            {telemetry.timeShort}
          </span>
          <div className="flex h-3.5 items-end gap-[2px]" aria-hidden="true">
            {[
              { dur: "620ms", delay: "0ms" },
              { dur: "780ms", delay: "140ms" },
              { dur: "540ms", delay: "260ms" },
              { dur: "710ms", delay: "90ms" },
            ].map((bar, idx) => (
              <span
                key={idx}
                className="eq-bar-anim w-[2.5px] rounded-full"
                style={
                  {
                    height: "12px",
                    backgroundColor: accentHex,
                    "--eq-dur": bar.dur,
                    "--eq-delay": bar.delay,
                  } as React.CSSProperties
                }
              />
            ))}
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full w-full items-center justify-between gap-3 px-4">
      <div className="flex items-center gap-2">
        {character === "cat" ? (
          <PillCharacter isPlaying={false} hovered={hovered} />
        ) : (
          <span
            className="h-2 w-2 rounded-full"
            style={{ backgroundColor: "var(--island-ok)" }}
          />
        )}
        <span className="font-mono-tabular text-[12.5px] font-semibold tracking-[-0.02em] text-[var(--island-text-primary)]">
          {telemetry.timeShort}
        </span>
      </div>

      <div className="flex items-center gap-2 text-[11px] text-[var(--island-text-secondary)]">
        {telemetry.batteryPercent !== null ? (
          <span className="font-mono-tabular inline-flex items-center gap-1">
            {telemetry.isCharging ? (
              <BatteryCharging
                className="h-3.5 w-3.5 text-[var(--island-ok)]"
                strokeWidth={1.85}
              />
            ) : (
              <BatteryMedium className="h-3.5 w-3.5" strokeWidth={1.85} />
            )}
            {telemetry.batteryPercent}%
          </span>
        ) : (
          <span className="font-mono-tabular">
            CPU {Math.round(telemetry.cpuPercent)}%
          </span>
        )}
      </div>
    </div>
  );
}
