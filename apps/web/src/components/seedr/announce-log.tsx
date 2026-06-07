import { Badge } from "@seedr/ui/components/badge";
import { cn } from "@seedr/ui/lib/utils";
import { AlertTriangle, ArrowRight, Radio } from "lucide-react";
import * as React from "react";

import { formatBytes, formatTimestamp } from "@/lib/format";
import type { LogEntry } from "@/lib/seedr";

const EVENT_VARIANT: Record<
  string,
  "default" | "success" | "warning" | "muted"
> = {
  started: "success",
  completed: "success",
  update: "muted",
  stopped: "warning",
};

export function AnnounceLog({ entries }: { entries: LogEntry[] }) {
  const ref = React.useRef<HTMLOListElement>(null);
  const lastLen = React.useRef(entries.length);
  React.useLayoutEffect(() => {
    if (entries.length > lastLen.current) {
      ref.current?.scrollTo({ top: 0, behavior: "smooth" });
    }
    lastLen.current = entries.length;
  }, [entries.length]);

  if (entries.length === 0) {
    return (
      <div className="flex h-32 items-center justify-center border border-dashed border-border text-xs text-muted-foreground">
        Tracker traffic will appear here.
      </div>
    );
  }

  return (
    <ol
      ref={ref}
      className="max-h-[420px] divide-y divide-border overflow-y-auto border border-border bg-card"
    >
      {entries.map((entry, i) => (
        <li
          key={`${entry.at}-${i}`}
          className={cn(
            "grid grid-cols-[auto_1fr_auto] items-center gap-3 px-3 py-2 text-xs",
            entry.kind === "announce_failed" && "bg-destructive/5",
          )}
        >
          <span className="font-mono text-[10px] text-muted-foreground">
            {formatTimestamp(entry.at)}
          </span>
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              {entry.kind === "announce" ? (
                <Radio className="size-3 text-emerald-500" />
              ) : (
                <AlertTriangle className="size-3 text-destructive" />
              )}
              <Badge variant={EVENT_VARIANT[entry.event] ?? "outline"}>
                {entry.event}
              </Badge>
              {entry.kind === "announce" ? (
                <span className="font-mono text-[10px] text-muted-foreground">
                  ↑{formatBytes(entry.uploaded)} ↓
                  {formatBytes(entry.downloaded)} ⟲{formatBytes(entry.left)}
                </span>
              ) : (
                <span className="font-mono text-[10px] text-destructive">
                  {entry.error}
                </span>
              )}
            </div>
            <div className="mt-0.5 truncate font-mono text-[10px] text-muted-foreground">
              <ArrowRight className="mr-1 inline size-3" />
              {entry.tracker}
            </div>
          </div>
          {entry.kind === "announce" && (
            <div className="text-right font-mono text-[10px] text-muted-foreground">
              {entry.response.seeders ?? "?"}S /{" "}
              {entry.response.leechers ?? "?"}L
              <br />
              i={entry.response.interval_secs}s
            </div>
          )}
        </li>
      ))}
    </ol>
  );
}
