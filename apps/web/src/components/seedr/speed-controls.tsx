import { Input } from "@seedr/ui/components/input";
import { Label } from "@seedr/ui/components/label";
import { cn } from "@seedr/ui/lib/utils";
import { ArrowDownCircle, ArrowUpCircle, Clock } from "lucide-react";
import * as React from "react";

import { bpsToSlider, formatBytesPerSec, sliderToBps } from "@/lib/format";

export type Speeds = {
  upload_bps: number;
  download_bps: number;
  interval_secs: number;
};

const PRESETS: { label: string; value: Partial<Speeds> }[] = [
  { label: "Idle", value: { upload_bps: 0, download_bps: 0 } },
  { label: "Slow", value: { upload_bps: 64 * 1024, download_bps: 256 * 1024 } },
  {
    label: "Cable",
    value: { upload_bps: 1024 * 1024, download_bps: 8 * 1024 * 1024 },
  },
  {
    label: "Fiber",
    value: { upload_bps: 10 * 1024 * 1024, download_bps: 50 * 1024 * 1024 },
  },
];

type Props = {
  value: Speeds;
  onChange: (next: Speeds) => void;
  disabled?: boolean;
};

export function SpeedControls({ value, onChange, disabled }: Props) {
  const update = (patch: Partial<Speeds>) => onChange({ ...value, ...patch });

  return (
    <div className={cn("space-y-4", disabled && "opacity-70")}>
      <div className="flex flex-wrap gap-1.5">
        <span className="self-center pr-1 text-[10px] uppercase tracking-wider text-muted-foreground">
          Preset
        </span>
        {PRESETS.map((p) => (
          <button
            key={p.label}
            type="button"
            disabled={disabled}
            onClick={() => update(p.value)}
            className="border border-border bg-background px-2 py-0.5 text-[10px] uppercase tracking-wider transition-colors hover:bg-muted disabled:opacity-50"
          >
            {p.label}
          </button>
        ))}
      </div>

      <SpeedSlider
        icon={<ArrowUpCircle className="size-3.5 text-emerald-500" />}
        label="Upload"
        bps={value.upload_bps}
        onChange={(bps) => update({ upload_bps: bps })}
        disabled={disabled}
      />
      <SpeedSlider
        icon={<ArrowDownCircle className="size-3.5 text-sky-500" />}
        label="Download"
        bps={value.download_bps}
        onChange={(bps) => update({ download_bps: bps })}
        disabled={disabled}
      />

      <div className="grid gap-1.5">
        <Label className="text-[10px] uppercase tracking-wider text-muted-foreground">
          <Clock className="size-3.5" /> Announce interval
        </Label>
        <div className="flex items-center gap-2">
          <Input
            type="number"
            min={15}
            max={86400}
            disabled={disabled}
            value={value.interval_secs}
            onChange={(e) => {
              const n = Number.parseInt(e.target.value, 10);
              if (Number.isFinite(n))
                update({ interval_secs: Math.max(15, n) });
            }}
            className="w-24"
          />
          <span className="text-xs text-muted-foreground">
            seconds (min 15, tracker may force more)
          </span>
        </div>
      </div>
    </div>
  );
}

function SpeedSlider({
  icon,
  label,
  bps,
  onChange,
  disabled,
}: {
  icon: React.ReactNode;
  label: string;
  bps: number;
  onChange: (bps: number) => void;
  disabled?: boolean;
}) {
  const [slider, setSlider] = React.useState(() => bpsToSlider(bps));
  // Keep slider in sync if parent changes the underlying value (preset clicks).
  React.useEffect(() => {
    setSlider(bpsToSlider(bps));
  }, [bps]);

  return (
    <div className="grid gap-1.5">
      <div className="flex items-center justify-between">
        <Label className="text-[10px] uppercase tracking-wider text-muted-foreground">
          {icon} {label}
        </Label>
        <span className="font-mono text-xs">{formatBytesPerSec(bps)}</span>
      </div>
      <input
        type="range"
        min={0}
        max={100}
        step={1}
        disabled={disabled}
        value={slider}
        onChange={(e) => {
          const v = Number.parseInt(e.target.value, 10);
          setSlider(v);
          onChange(sliderToBps(v));
        }}
        className="h-1.5 w-full cursor-pointer appearance-none rounded-none bg-muted accent-primary disabled:cursor-not-allowed disabled:opacity-50"
      />
    </div>
  );
}
