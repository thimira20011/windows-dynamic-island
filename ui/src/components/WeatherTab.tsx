import {
  Cloud,
  CloudFog,
  CloudLightning,
  CloudRain,
  CloudSnow,
  CloudSun,
  Droplets,
  Loader2,
  MapPin,
  RefreshCw,
  Search,
  Sun,
  Wind,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  getWeatherForecast,
  searchWeatherLocations,
  setWeatherLocation,
} from "../lib/bridge";
import type { WeatherLocation, WeatherSnapshot } from "../types";

interface WeatherTabProps {
  weather: WeatherSnapshot | null;
  useFahrenheit: boolean;
  onWeatherChange: (snap: WeatherSnapshot) => void;
  onNotice: (msg: string) => void;
}

function fmtTemp(tempC: number, useFahrenheit: boolean): string {
  const val = useFahrenheit ? (tempC * 9) / 5 + 32 : tempC;
  return `${Math.round(val)}°`;
}

function fmtWind(windKmh: number, useFahrenheit: boolean): string {
  if (useFahrenheit) {
    return `${Math.round(windKmh * 0.621371)} mph`;
  }
  return `${Math.round(windKmh)} km/h`;
}

export function WeatherGlyph({ icon, className = "h-4 w-4" }: { icon: string; className?: string }) {
  switch (icon) {
    case "clear":
      return <Sun className={className} style={{ color: "var(--island-accent-amber)" }} strokeWidth={1.9} />;
    case "partlyCloudy":
      return <CloudSun className={className} style={{ color: "var(--island-accent-amber)" }} strokeWidth={1.9} />;
    case "fog":
      return <CloudFog className={className} style={{ color: "var(--island-text-secondary)" }} strokeWidth={1.9} />;
    case "rain":
      return <CloudRain className={className} style={{ color: "var(--island-accent-sky)" }} strokeWidth={1.9} />;
    case "snow":
      return <CloudSnow className={className} style={{ color: "var(--island-accent-cyan)" }} strokeWidth={1.9} />;
    case "storm":
      return <CloudLightning className={className} style={{ color: "var(--island-accent-violet)" }} strokeWidth={1.9} />;
    default:
      return <Cloud className={className} style={{ color: "var(--island-text-secondary)" }} strokeWidth={1.9} />;
  }
}

export function WeatherTab({
  weather,
  useFahrenheit,
  onWeatherChange,
  onNotice,
}: WeatherTabProps) {
  const [loading, setLoading] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<WeatherLocation[]>([]);

  const fetchForecast = useCallback(
    (force = false) => {
      setLoading(true);
      void getWeatherForecast(force)
        .then((snap) => onWeatherChange(snap))
        .catch((e) => onNotice(`Weather unavailable: ${String(e)}`))
        .finally(() => setLoading(false));
    },
    [onWeatherChange, onNotice]
  );

  useEffect(() => {
    if (!weather) {
      fetchForecast(false);
    }
  }, [weather, fetchForecast]);

  useEffect(() => {
    if (!searchOpen || query.trim().length < 2) {
      setResults([]);
      return;
    }
    const id = window.setTimeout(() => {
      void searchWeatherLocations(query.trim())
        .then(setResults)
        .catch(() => setResults([]));
    }, 260);
    return () => window.clearTimeout(id);
  }, [query, searchOpen]);

  return (
    <div className="tab-enter flex h-full flex-col gap-2.5">
      {/* Top bar: city + search + refresh */}
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5">
          <MapPin className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--island-accent-sky)" }} />
          <span className="truncate text-[12.5px] font-semibold text-[var(--island-text-primary)]">
            {weather
              ? `${weather.location.name}${weather.location.country ? `, ${weather.location.country}` : ""}`
              : "Loading location..."}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          {searchOpen ? (
            <div className="relative">
              <input
                type="text"
                autoFocus
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    setSearchOpen(false);
                    setQuery("");
                  }
                }}
                placeholder="Search city..."
                className="h-7 w-44 rounded-lg border border-[var(--island-hairline)] bg-[var(--island-surface)] px-2.5 text-[11.5px] text-[var(--island-text-primary)] outline-none focus:border-sky-400/60"
              />
              {results.length > 0 && (
                <div
                  className="absolute top-8 right-0 z-30 w-56 overflow-hidden rounded-xl p-1 shadow-2xl"
                  style={{
                    backgroundColor: "var(--island-popover)",
                    border: "1px solid var(--island-hairline)",
                  }}
                >
                  {results.map((loc) => (
                    <button
                      key={`${loc.latitude}-${loc.longitude}`}
                      type="button"
                      onClick={() => {
                        setSearchOpen(false);
                        setQuery("");
                        setResults([]);
                        setLoading(true);
                        void setWeatherLocation(loc)
                          .then((snap) => onWeatherChange(snap))
                          .catch((e) => onNotice(String(e)))
                          .finally(() => setLoading(false));
                      }}
                      className="flex w-full cursor-pointer flex-col rounded-lg px-2.5 py-1.5 text-left hover:bg-[var(--island-surface-hover)]"
                    >
                      <span className="text-[11.5px] font-semibold text-[var(--island-text-primary)]">
                        {loc.name}
                      </span>
                      <span className="text-[10px] text-[var(--island-text-muted)]">
                        {[loc.region, loc.country].filter(Boolean).join(", ")}
                      </span>
                    </button>
                  ))}
                </div>
              )}
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setSearchOpen(true)}
              className="inline-flex cursor-pointer items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)]"
            >
              <Search className="h-3 w-3" />
              Change city
            </button>
          )}

          <button
            type="button"
            disabled={loading}
            onClick={() => fetchForecast(true)}
            className="island-focus-ring flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg text-[var(--island-text-secondary)] hover:bg-[var(--island-surface-hover)] hover:text-[var(--island-text-primary)] disabled:opacity-40"
            title="Refresh forecast"
            aria-label="Refresh weather forecast"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          </button>
        </div>
      </div>

      {!weather ? (
        <div className="flex flex-1 items-center justify-center gap-2 text-xs text-[var(--island-text-secondary)]">
          <Loader2 className="h-4 w-4 animate-spin text-sky-400" />
          Fetching Open-Meteo forecast...
        </div>
      ) : (
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(0,1.05fr)_minmax(0,1fr)] gap-2.5">
          {/* Left: Hero Current Conditions + Hourly Strip */}
          <div className="flex min-w-0 flex-col gap-2">
            <div
              className="flex items-center justify-between rounded-[16px] px-4 py-3"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              <div>
                <div className="font-mono-tabular text-[34px] leading-none font-bold tracking-[-0.04em] text-[var(--island-text-primary)]">
                  {fmtTemp(weather.tempC, useFahrenheit)}
                </div>
                <div className="mt-1 text-[12px] font-medium text-[var(--island-text-secondary)]">
                  {weather.conditionLabel}
                </div>
                <div className="mt-1.5 flex items-center gap-3 text-[10.5px] text-[var(--island-text-muted)]">
                  <span>Feels {fmtTemp(weather.feelsLikeC, useFahrenheit)}</span>
                  <span className="inline-flex items-center gap-0.5">
                    <Droplets className="h-3 w-3" style={{ color: "var(--island-accent-sky)" }} />
                    {weather.humidity}%
                  </span>
                  <span className="inline-flex items-center gap-0.5">
                    <Wind className="h-3 w-3 text-[var(--island-text-secondary)]" />
                    {fmtWind(weather.windKmh, useFahrenheit)}
                  </span>
                </div>
              </div>
              <WeatherGlyph icon={weather.icon} className="h-11 w-11 shrink-0" />
            </div>

            {/* Hourly mini strip */}
            <div
              className="no-scrollbar flex flex-1 items-center gap-1.5 overflow-x-auto overflow-y-hidden rounded-[14px] px-2.5 py-2"
              style={{
                backgroundColor: "var(--island-surface)",
                border: "1px solid var(--island-hairline)",
              }}
            >
              {weather.hourly.slice(0, 7).map((h) => (
                <div
                  key={h.timeLabel}
                  className="flex min-w-[44px] flex-1 flex-col items-center justify-center gap-1 rounded-lg py-1"
                >
                  <span className="font-mono-tabular text-[10px] text-[var(--island-text-muted)]">
                    {h.timeLabel.slice(0, 5)}
                  </span>
                  <WeatherGlyph icon={h.icon} className="h-3.5 w-3.5" />
                  <span className="font-mono-tabular text-[11.5px] font-semibold text-[var(--island-text-primary)]">
                    {fmtTemp(h.tempC, useFahrenheit)}
                  </span>
                </div>
              ))}
            </div>
          </div>

          {/* Right: 7-Day Forecast List */}
          <div
            className="no-scrollbar flex min-h-0 flex-col justify-between overflow-y-auto rounded-[16px] px-3 py-2"
            style={{
              backgroundColor: "var(--island-surface)",
              border: "1px solid var(--island-hairline)",
            }}
          >
            {weather.daily.map((d) => (
              <div
                key={d.dayLabel}
                className="flex items-center justify-between gap-2 py-1 text-[11.5px]"
              >
                <span className="w-11 font-medium text-[var(--island-text-primary)]">
                  {d.dayLabel}
                </span>
                <div className="flex items-center gap-1.5">
                  <WeatherGlyph icon={d.icon} className="h-3.5 w-3.5" />
                  <span
                    className="font-mono-tabular w-7 text-[10.5px]"
                    style={{ color: "var(--island-accent-sky)" }}
                  >
                    {d.precipProb > 0 ? `${d.precipProb}%` : ""}
                  </span>
                </div>
                <div className="font-mono-tabular flex items-center gap-1.5">
                  <span className="text-[var(--island-text-muted)]">
                    {fmtTemp(d.minC, useFahrenheit)}
                  </span>
                  <span
                    className="h-1 w-8 overflow-hidden rounded-full"
                    style={{ backgroundColor: "var(--island-track)" }}
                  >
                    <span
                      className="block h-full w-3/4 rounded-full"
                      style={{
                        background:
                          "linear-gradient(to right, var(--island-accent-sky), var(--island-accent-amber))",
                      }}
                    />
                  </span>
                  <span className="font-semibold text-[var(--island-text-primary)]">
                    {fmtTemp(d.maxC, useFahrenheit)}
                  </span>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
