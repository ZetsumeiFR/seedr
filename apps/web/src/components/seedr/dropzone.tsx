import { Button } from "@seedr/ui/components/button";
import { cn } from "@seedr/ui/lib/utils";
import { FileUp, Loader2 } from "lucide-react";
import * as React from "react";
import { toast } from "sonner";

import { parseTorrentBytes, type TorrentInfo } from "@/lib/seedr";

export type LoadedTorrent = {
  info: TorrentInfo;
  bytes: Uint8Array;
  fileName: string;
};

export function Dropzone({
  onLoaded,
}: {
  onLoaded: (t: LoadedTorrent) => void;
}) {
  const inputRef = React.useRef<HTMLInputElement>(null);
  const [isDragging, setDragging] = React.useState(false);
  const [isParsing, setParsing] = React.useState(false);

  const ingest = React.useCallback(
    async (file: File) => {
      if (!file.name.toLowerCase().endsWith(".torrent")) {
        toast.error("Not a .torrent file", { description: file.name });
        return;
      }
      setParsing(true);
      try {
        const buf = new Uint8Array(await file.arrayBuffer());
        const info = await parseTorrentBytes(buf);
        onLoaded({ info, bytes: buf, fileName: file.name });
        toast.success(`Loaded ${info.name}`);
      } catch (err) {
        toast.error("Could not parse torrent", {
          description: err instanceof Error ? err.message : String(err),
        });
      } finally {
        setParsing(false);
      }
    },
    [onLoaded],
  );

  return (
    <div
      onDragOver={(e) => {
        e.preventDefault();
        setDragging(true);
      }}
      onDragLeave={() => setDragging(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragging(false);
        const file = e.dataTransfer.files?.[0];
        if (file) void ingest(file);
      }}
      className={cn(
        "group flex flex-col items-center justify-center gap-4 border border-dashed border-border bg-card/30 px-6 py-16 text-center transition-colors",
        isDragging && "border-primary bg-primary/5",
      )}
    >
      <div className="flex size-12 items-center justify-center bg-muted text-muted-foreground ring-1 ring-foreground/10">
        {isParsing ? (
          <Loader2 className="size-5 animate-spin" />
        ) : (
          <FileUp className="size-5" />
        )}
      </div>
      <div className="space-y-1">
        <p className="text-sm font-medium">Drop a .torrent file here</p>
        <p className="text-xs text-muted-foreground">
          Parsed locally — no peers, no disk I/O. Tracker traffic only.
        </p>
      </div>
      <input
        ref={inputRef}
        type="file"
        accept=".torrent,application/x-bittorrent"
        hidden
        onChange={(e) => {
          const file = e.target.files?.[0];
          if (file) void ingest(file);
          e.target.value = "";
        }}
      />
      <Button
        variant="outline"
        size="sm"
        disabled={isParsing}
        onClick={() => inputRef.current?.click()}
      >
        Browse files
      </Button>
    </div>
  );
}
