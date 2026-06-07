import { Badge } from "@seedr/ui/components/badge";
import { Progress } from "@seedr/ui/components/progress";
import { ArrowDown, ArrowUp, Clock, Users } from "lucide-react";
import * as React from "react";

import {
  formatBytes,
  formatBytesPerSec,
  formatDuration,
  formatRatio,
  formatTimestamp,
} from "@/lib/format";
import type { SessionSnapshot, SessionStatus } from "@/lib/seedr";

type Props = {
  snapshot: SessionSnapshot;
};

const STATUS_VARIANT: Record<
  SessionStatus,
  "default" | "secondary" | "success" | "warning" | "destructive" | "muted"
> = {
  idle: "muted",
  announcing: "secondary",
  leeching: "default",
  seeding: "success",
  stopping: "warning",
  stopped: "muted",
  error: "destructive",
};

export function StatsPanel({ snapshot }: Props) {
  const { stats, torrent, peer_id } = snapshot;
  const total = torrent.total_size;

  // 1 Hz wall clock for interpolation between announces.
  const [now, setNow] = React.useState(() => Math.floor(Date.now() / 1000));
  React.useEffect(() => {
    const i = window.setInterval(
      () => setNow(Math.floor(Date.now() / 1000)),
      1000,
    );
    return () => window.clearInterval(i);
  }, []);

  // The backend only commits counters when it actually announces. Between
  // announces we interpolate locally so the UI feels alive without lying
  // about what was reported to the tracker - the announce log keeps the
  // ground truth (committed values per request).
  const isAccumulating =
    stats.status === "leeching" || stats.status === "seeding";
  const sinceLastAnnounce =
    isAccumulating && stats.last_announce_at
      ? Math.max(0, now - stats.last_announce_at)
      : 0;
  const uploadedLive = stats.uploaded + stats.upload_bps * sinceLastAnnounce;
  const downloadedLive = Math.min(
    total || stats.downloaded,
    stats.downloaded + stats.download_bps * sinceLastAnnounce,
  );
  const leftLive =
    total > 0 ? Math.max(0, total - downloadedLive) : stats.left;
  const elapsedLive = stats.started_at_unix
    ? Math.max(stats.elapsed_secs, now - stats.started_at_unix)
    : stats.elapsed_secs;

  const progressPct = total > 0 ? (downloadedLive / total) * 100 : 0;
  const ratio = formatRatio(uploadedLive, downloadedLive);
  const nextIn = stats.next_announce_at
    ? Math.max(0, stats.next_announce_at - now)
    : null;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-2 text-xs">
        <Badge variant={STATUS_VARIANT[stats.status]}>{stats.status}</Badge>
        <span className="text-muted-foreground">
          peer_id <span className="font-mono">{peer_id}</span>
        </span>
        {stats.last_response?.tracker_id && (
          <span className="text-muted-foreground">
            tracker_id{" "}
            <span className="font-mono">{stats.last_response.tracker_id}</span>
          </span>
        )}
      </div>

      <div className="space-y-1.5">
        <div className="flex items-baseline justify-between gap-2 text-xs">
          <span className="text-muted-foreground">
            {formatBytes(downloadedLive)} / {formatBytes(total)}
          </span>
          <span className="font-mono">{progressPct.toFixed(2)}%</span>
        </div>
        <Progress value={downloadedLive} max={total || 1} />
      </div>

      <div className="grid grid-cols-2 gap-px overflow-hidden bg-border md:grid-cols-4">
        <Tile
          icon={<ArrowUp className="size-3 text-emerald-500" />}
          label="Uploaded"
          value={formatBytes(uploadedLive)}
          sub={formatBytesPerSec(stats.upload_bps)}
        />
        <Tile
          icon={<ArrowDown className="size-3 text-sky-500" />}
          label="Downloaded"
          value={formatBytes(downloadedLive)}
          sub={formatBytesPerSec(stats.download_bps)}
        />
        <Tile
          icon={null}
          label="Ratio"
          value={ratio}
          sub={`${formatBytes(leftLive)} left`}
        />
        <Tile
          icon={<Clock className="size-3" />}
          label="Elapsed"
          value={formatDuration(elapsedLive)}
          sub={nextIn !== null ? `next in ${nextIn}s` : "—"}
        />
      </div>

      <div className="grid gap-x-4 gap-y-1 text-xs md:grid-cols-2">
        <KV label="Tracker" value={stats.last_tracker ?? "—"} mono />
        <KV
          label="Peers"
          value={
            <span className="inline-flex items-center gap-2 font-mono">
              <Users className="size-3 text-muted-foreground" />
              {stats.last_response?.seeders ?? "?"} S /{" "}
              {stats.last_response?.leechers ?? "?"} L
              <span className="text-muted-foreground">
                ({stats.last_response?.peer_count ?? 0} returned)
              </span>
            </span>
          }
        />
        <KV
          label="Last announce"
          value={formatTimestamp(stats.last_announce_at)}
          mono
        />
        <KV
          label="Cadence"
          value={`${stats.announces_ok} ok / ${stats.announces_failed} err`}
          mono
        />
      </div>

      {stats.last_response?.warning && (
        <p className="border-l-2 border-amber-500 bg-amber-500/5 px-2 py-1 text-xs text-amber-600 dark:text-amber-400">
          Tracker warning: {stats.last_response.warning}
        </p>
      )}
      {stats.last_error && (
        <p className="border-l-2 border-destructive bg-destructive/5 px-2 py-1 font-mono text-xs text-destructive">
          {stats.last_error}
        </p>
      )}
    </div>
  );
}

function Tile({
  icon,
  label,
  value,
  sub,
}: {
  icon: React.ReactNode;
  label: string;
  value: React.ReactNode;
  sub: React.ReactNode;
}) {
  return (
    <div className="space-y-0.5 bg-card p-3">
      <div className="flex items-center gap-1.5 text-[10px] uppercase tracking-wider text-muted-foreground">
        {icon} {label}
      </div>
      <div className="font-mono text-sm font-medium">{value}</div>
      <div className="font-mono text-[10px] text-muted-foreground">{sub}</div>
    </div>
  );
}

function KV({
  label,
  value,
  mono,
}: {
  label: string;
  value: React.ReactNode;
  mono?: boolean;
}) {
  return (
    <div className="flex items-baseline gap-2 truncate">
      <span className="shrink-0 text-[10px] uppercase tracking-wider text-muted-foreground">
        {label}
      </span>
      <span className={mono ? "truncate font-mono" : "truncate"}>{value}</span>
    </div>
  );
}
