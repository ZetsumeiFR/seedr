import { Badge } from "@seedr/ui/components/badge";
import { Button } from "@seedr/ui/components/button";
import { Separator } from "@seedr/ui/components/separator";
import { FileText, Files, Hash, Lock, RotateCcw } from "lucide-react";

import { formatBytes, shortHex } from "@/lib/format";
import type { TorrentInfo } from "@/lib/seedr";

type Props = {
  info: TorrentInfo;
  fileName: string;
  onReset: () => void;
  disabled?: boolean;
};

export function TorrentSummary({ info, fileName, onReset, disabled }: Props) {
  return (
    <div className="grid gap-3">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0 space-y-1">
          <div className="flex items-center gap-2 text-xs text-muted-foreground">
            {info.files.length > 1 ? (
              <Files className="size-3.5" />
            ) : (
              <FileText className="size-3.5" />
            )}
            <span className="truncate">{fileName}</span>
          </div>
          <h2 className="text-sm font-medium leading-tight break-words">
            {info.name}
          </h2>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="Swap torrent"
          disabled={disabled}
          onClick={onReset}
        >
          <RotateCcw />
        </Button>
      </div>

      <Separator />

      <dl className="grid grid-cols-2 gap-x-4 gap-y-2 text-xs">
        <Stat label="Size" value={formatBytes(info.total_size)} />
        <Stat
          label="Pieces"
          value={`${info.piece_count} × ${formatBytes(info.piece_length)}`}
        />
        <Stat label="Files" value={info.files.length.toString()} />
        <Stat label="Trackers" value={info.trackers.length.toString()} />
        <Stat
          label="Info hash"
          value={
            <span className="font-mono" title={info.info_hash_hex}>
              {shortHex(info.info_hash_hex, 8, 6)}
            </span>
          }
        />
        <Stat
          label="Flags"
          value={
            <span className="flex flex-wrap gap-1">
              {info.is_private && (
                <Badge variant="warning">
                  <Lock /> private
                </Badge>
              )}
              {info.created_by && (
                <Badge variant="muted">{info.created_by}</Badge>
              )}
              {!info.is_private && !info.created_by && (
                <span className="text-muted-foreground">none</span>
              )}
            </span>
          }
        />
      </dl>

      {info.comment && (
        <p className="border-l-2 border-border pl-2 text-xs italic text-muted-foreground">
          {info.comment}
        </p>
      )}

      <details className="group">
        <summary className="cursor-pointer text-xs text-muted-foreground hover:text-foreground">
          <Hash className="mr-1 inline size-3" />
          {info.trackers.length} tracker URL
          {info.trackers.length === 1 ? "" : "s"}
        </summary>
        <ul className="mt-2 space-y-0.5 font-mono text-[11px] text-muted-foreground">
          {info.trackers.map((t, i) => (
            <li key={`${t}-${i}`} className="truncate" title={t}>
              {i + 1}. {t}
            </li>
          ))}
        </ul>
      </details>
    </div>
  );
}

function Stat({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="space-y-0.5">
      <dt className="text-[10px] uppercase tracking-wider text-muted-foreground">
        {label}
      </dt>
      <dd className="font-medium">{value}</dd>
    </div>
  );
}
