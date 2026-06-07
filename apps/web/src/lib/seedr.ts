import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type TorrentFile = {
  path: string;
  length: number;
};

export type TorrentInfo = {
  name: string;
  info_hash_hex: string;
  total_size: number;
  piece_length: number;
  piece_count: number;
  is_private: boolean;
  files: TorrentFile[];
  trackers: string[];
  comment: string | null;
  created_by: string | null;
  creation_date: number | null;
};

export type SessionConfig = {
  upload_bps: number;
  download_bps: number;
  interval_secs: number;
  port?: number | null;
  user_agent?: string | null;
  seeding_only: boolean;
};

export type SessionStatus =
  | "idle"
  | "announcing"
  | "leeching"
  | "seeding"
  | "stopping"
  | "stopped"
  | "error";

export type AnnounceResponse = {
  interval_secs: number;
  min_interval_secs: number | null;
  seeders: number | null;
  leechers: number | null;
  peer_count: number;
  warning: string | null;
  tracker_id: string | null;
};

export type SessionStats = {
  uploaded: number;
  downloaded: number;
  left: number;
  upload_bps: number;
  download_bps: number;
  interval_secs: number;
  elapsed_secs: number;
  started_at_unix: number;
  last_announce_at: number | null;
  next_announce_at: number | null;
  last_tracker: string | null;
  last_response: AnnounceResponse | null;
  last_error: string | null;
  status: SessionStatus;
  announces_ok: number;
  announces_failed: number;
};

export type SessionSnapshot = {
  id: string;
  torrent: TorrentInfo;
  peer_id: string;
  stats: SessionStats;
};

export type LogEntry =
  | {
      kind: "announce";
      tracker: string;
      event: "started" | "update" | "completed" | "stopped";
      uploaded: number;
      downloaded: number;
      left: number;
      response: AnnounceResponse;
      at: number;
    }
  | {
      kind: "announce_failed";
      tracker: string;
      event: string;
      error: string;
      at: number;
    };

export type SessionEvent = {
  session_id: string;
  snapshot: SessionSnapshot;
  log: LogEntry | null;
};

export async function parseTorrentBytes(
  bytes: Uint8Array,
): Promise<TorrentInfo> {
  // Tauri serializes Uint8Array to JSON as { 0: n, 1: n, ... }; convert to
  // a real number array so it gets deserialized into Vec<u8> on the Rust side.
  return invoke<TorrentInfo>("parse_torrent_bytes", {
    bytes: Array.from(bytes),
  });
}

export async function startSession(
  torrentBytes: Uint8Array,
  config: SessionConfig,
): Promise<SessionSnapshot> {
  return invoke<SessionSnapshot>("start_session", {
    torrentBytes: Array.from(torrentBytes),
    config,
  });
}

export async function stopSession(sessionId: string): Promise<void> {
  return invoke("stop_session", { sessionId });
}

export async function forceComplete(sessionId: string): Promise<void> {
  return invoke("force_complete", { sessionId });
}

export async function updateSessionConfig(
  sessionId: string,
  config: SessionConfig,
): Promise<void> {
  return invoke("update_session_config", { sessionId, config });
}

export async function listSessions(): Promise<SessionSnapshot[]> {
  return invoke<SessionSnapshot[]>("list_sessions");
}

export function onSessionUpdate(
  handler: (ev: SessionEvent) => void,
): Promise<UnlistenFn> {
  return listen<SessionEvent>("seedr://session-update", (e) =>
    handler(e.payload),
  );
}
