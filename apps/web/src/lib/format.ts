const SIZE_UNITS = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"] as const;

export function formatBytes(bytes: number, fractionDigits = 2): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const i = Math.min(
    SIZE_UNITS.length - 1,
    Math.floor(Math.log(bytes) / Math.log(1024)),
  );
  const value = bytes / 1024 ** i;
  return `${value.toFixed(i === 0 ? 0 : fractionDigits)} ${SIZE_UNITS[i]}`;
}

export function formatBytesPerSec(bps: number): string {
  return `${formatBytes(bps)}/s`;
}

export function formatRatio(uploaded: number, downloaded: number): string {
  if (downloaded <= 0) return uploaded > 0 ? "∞" : "0.00";
  return (uploaded / downloaded).toFixed(2);
}

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "0s";
  const s = Math.floor(seconds);
  const days = Math.floor(s / 86400);
  const hours = Math.floor((s % 86400) / 3600);
  const minutes = Math.floor((s % 3600) / 60);
  const secs = s % 60;
  const parts: string[] = [];
  if (days > 0) parts.push(`${days}d`);
  if (hours > 0 || days > 0) parts.push(`${hours}h`);
  if (minutes > 0 || hours > 0 || days > 0) parts.push(`${minutes}m`);
  parts.push(`${secs}s`);
  return parts.join(" ");
}

export function formatTimestamp(unixSecs: number | null | undefined): string {
  if (!unixSecs) return "—";
  return new Date(unixSecs * 1000).toLocaleTimeString();
}

export function shortHex(hex: string, head = 6, tail = 4): string {
  if (hex.length <= head + tail + 1) return hex;
  return `${hex.slice(0, head)}…${hex.slice(-tail)}`;
}

const SPEED_PRESETS_KBPS = [0, 64, 256, 1024, 4096, 10240, 51200] as const;

/** Map a 0..100 slider value to a non-linear KB/s speed. */
export function sliderToBps(slider: number): number {
  const clamped = Math.max(0, Math.min(100, slider));
  const span = SPEED_PRESETS_KBPS.length - 1;
  const idx = (clamped / 100) * span;
  const lo = Math.floor(idx);
  const hi = Math.min(span, lo + 1);
  const frac = idx - lo;
  const loKb = SPEED_PRESETS_KBPS[lo] ?? 0;
  const hiKb = SPEED_PRESETS_KBPS[hi] ?? loKb;
  const kbps = loKb + (hiKb - loKb) * frac;
  return Math.round(kbps * 1024);
}

export function bpsToSlider(bps: number): number {
  const kbps = bps / 1024;
  const span = SPEED_PRESETS_KBPS.length - 1;
  for (let i = 0; i < span; i++) {
    const lo = SPEED_PRESETS_KBPS[i] ?? 0;
    const hi = SPEED_PRESETS_KBPS[i + 1] ?? lo;
    if (kbps <= hi) {
      const frac = hi === lo ? 0 : (kbps - lo) / (hi - lo);
      return Math.round(((i + frac) / span) * 100);
    }
  }
  return 100;
}
