import { Badge } from "@seedr/ui/components/badge";
import { Button } from "@seedr/ui/components/button";
import {
  Card,
  CardContent,
  CardHeader,
  CardTitle,
} from "@seedr/ui/components/card";
import { Separator } from "@seedr/ui/components/separator";
import { createFileRoute } from "@tanstack/react-router";
import { CheckCircle2, Play, Square } from "lucide-react";
import * as React from "react";
import { toast } from "sonner";

import { AnnounceLog } from "@/components/seedr/announce-log";
import { Dropzone, type LoadedTorrent } from "@/components/seedr/dropzone";
import { SpeedControls, type Speeds } from "@/components/seedr/speed-controls";
import { StatsPanel } from "@/components/seedr/stats-panel";
import { TorrentSummary } from "@/components/seedr/torrent-summary";
import {
  forceComplete,
  type LogEntry,
  onSessionUpdate,
  type SessionSnapshot,
  type SessionConfig,
  startSession,
  stopSession,
  updateSessionConfig,
} from "@/lib/seedr";

export const Route = createFileRoute("/")({
  component: HomeComponent,
});

const DEFAULT_SPEEDS: Speeds = {
  upload_bps: 1024 * 1024, // 1 MiB/s
  download_bps: 4 * 1024 * 1024, // 4 MiB/s
  interval_secs: 1800,
};

const MAX_LOG_ENTRIES = 200;

function HomeComponent() {
  const [torrent, setTorrent] = React.useState<LoadedTorrent | null>(null);
  const [speeds, setSpeeds] = React.useState<Speeds>(DEFAULT_SPEEDS);
  const [seedingOnly, setSeedingOnly] = React.useState(false);
  const [snapshot, setSnapshot] = React.useState<SessionSnapshot | null>(null);
  const [log, setLog] = React.useState<LogEntry[]>([]);
  const [isLaunching, setLaunching] = React.useState(false);
  const [isStopping, setStopping] = React.useState(false);

  // Subscribe to backend updates once.
  React.useEffect(() => {
    const unlistenPromise = onSessionUpdate((ev) => {
      setSnapshot((current) => {
        // Ignore events for sessions we no longer track.
        if (current && current.id !== ev.session_id) return current;
        return ev.snapshot;
      });
      if (ev.log) {
        setLog((prev) => [ev.log!, ...prev].slice(0, MAX_LOG_ENTRIES));
      }
    });
    return () => {
      void unlistenPromise.then((un) => un());
    };
  }, []);

  // Push live config changes to a running session.
  const sessionId = snapshot?.id ?? null;
  React.useEffect(() => {
    if (!sessionId) return;
    const handle = window.setTimeout(() => {
      void updateSessionConfig(sessionId, {
        ...speeds,
        seeding_only: seedingOnly,
      }).catch(() => {});
    }, 250);
    return () => window.clearTimeout(handle);
  }, [sessionId, speeds, seedingOnly]);

  const handleStart = async () => {
    if (!torrent) return;
    setLaunching(true);
    try {
      const cfg: SessionConfig = { ...speeds, seeding_only: seedingOnly };
      const snap = await startSession(torrent.bytes, cfg);
      setSnapshot(snap);
      setLog([]);
      toast.success("Session started", { description: snap.torrent.name });
    } catch (err) {
      toast.error("Failed to start", {
        description: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setLaunching(false);
    }
  };

  const handleStop = async () => {
    if (!snapshot) return;
    setStopping(true);
    try {
      await stopSession(snapshot.id);
      toast.success("Session stopped", {
        description: "Final 'stopped' announce was sent.",
      });
    } catch (err) {
      toast.error("Stop failed", {
        description: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setStopping(false);
      setSnapshot(null);
    }
  };

  const handleForceComplete = async () => {
    if (!snapshot) return;
    try {
      await forceComplete(snapshot.id);
      toast.success("Marked complete — next announce will fire 'completed'");
    } catch (err) {
      toast.error("Could not force complete", {
        description: err instanceof Error ? err.message : String(err),
      });
    }
  };

  const isRunning = snapshot !== null;

  return (
    <main className="container mx-auto max-w-5xl px-4 py-6">
      <div className="mb-6 flex items-end justify-between">
        <div>
          <h1 className="font-mono text-2xl font-medium tracking-tight">
            Seedr
          </h1>
          <p className="text-xs text-muted-foreground">
            Tracker-only BitTorrent ratio simulator. No peers. No disk. Just
            announces.
          </p>
        </div>
        <Badge variant="outline" className="font-mono">
          v0.1
        </Badge>
      </div>

      {!torrent ? (
        <Card>
          <CardContent className="p-0">
            <Dropzone onLoaded={setTorrent} />
          </CardContent>
        </Card>
      ) : (
        <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
          {/* Left column: torrent + config */}
          <div className="space-y-4">
            <Card>
              <CardHeader>
                <CardTitle>Torrent</CardTitle>
              </CardHeader>
              <CardContent>
                <TorrentSummary
                  info={torrent.info}
                  fileName={torrent.fileName}
                  onReset={() => {
                    if (isRunning) {
                      toast.warning("Stop the session first");
                      return;
                    }
                    setTorrent(null);
                    setSnapshot(null);
                    setLog([]);
                  }}
                  disabled={isRunning}
                />
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>Simulation</CardTitle>
              </CardHeader>
              <CardContent className="space-y-4">
                <SpeedControls value={speeds} onChange={setSpeeds} />
                <Separator />
                <label className="flex cursor-pointer items-center gap-2 text-xs">
                  <input
                    type="checkbox"
                    className="size-3.5 accent-primary"
                    checked={seedingOnly}
                    onChange={(e) => setSeedingOnly(e.target.checked)}
                    disabled={isRunning}
                  />
                  Start in seeding mode (left = 0, skip download phase)
                </label>
                <Separator />
                <div className="flex flex-wrap gap-2">
                  {!isRunning ? (
                    <Button
                      onClick={handleStart}
                      disabled={isLaunching}
                      size="sm"
                    >
                      <Play />{" "}
                      {isLaunching ? "Starting…" : "Start announce loop"}
                    </Button>
                  ) : (
                    <>
                      <Button
                        variant="destructive"
                        size="sm"
                        onClick={handleStop}
                        disabled={isStopping}
                      >
                        <Square /> {isStopping ? "Stopping…" : "Stop"}
                      </Button>
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={handleForceComplete}
                        disabled={snapshot?.stats.left === 0}
                      >
                        <CheckCircle2 /> Force completed
                      </Button>
                    </>
                  )}
                </div>
              </CardContent>
            </Card>
          </div>

          {/* Right column: live stats + log */}
          <div className="space-y-4">
            <Card>
              <CardHeader>
                <CardTitle>Live stats</CardTitle>
              </CardHeader>
              <CardContent>
                {snapshot ? (
                  <StatsPanel snapshot={snapshot} />
                ) : (
                  <p className="py-6 text-center text-xs text-muted-foreground">
                    Press <span className="font-mono">Start announce loop</span>{" "}
                    to begin.
                  </p>
                )}
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>Announce log</CardTitle>
              </CardHeader>
              <CardContent>
                <AnnounceLog entries={log} />
              </CardContent>
            </Card>
          </div>
        </div>
      )}
    </main>
  );
}
