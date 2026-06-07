//! Per-torrent simulation engine.
//!
//! Each session owns a tokio task that:
//!  1. Sends `started` to the tracker(s).
//!  2. Sleeps for `interval` seconds (or until cancellation).
//!  3. Increments `uploaded`/`downloaded` from configured speeds.
//!  4. Sends an `update` announce (or `completed` when transitioning to seed).
//!  5. On stop, sends a final `stopped` announce.
//!
//! Stats deltas are derived from wall-clock elapsed time, so a network hiccup
//! does NOT inflate counters - we cap by `now - last_tick`, not the configured
//! interval.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rand::Rng;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::{Mutex, Notify};
use uuid::Uuid;

use crate::torrent::TorrentInfo;
use crate::tracker::{self, AnnounceEvent, AnnounceRequest, AnnounceResponse, TrackerError};

const DEFAULT_USER_AGENT: &str = "qBittorrent/4.6.0";
const DEFAULT_PORT: u16 = 6881;
const DEFAULT_NUMWANT: u32 = 200;

#[derive(Debug, Clone, Deserialize)]
pub struct SessionConfig {
    /// Simulated upload speed in bytes per second.
    pub upload_bps: u64,
    /// Simulated download speed in bytes per second.
    pub download_bps: u64,
    /// User-requested interval between announces (capped against tracker min).
    pub interval_secs: u64,
    /// Local listen port advertised to the tracker.
    pub port: Option<u16>,
    /// HTTP User-Agent header (default mimics qBittorrent).
    pub user_agent: Option<String>,
    /// Start in seeding mode: skips download and reports `left=0` immediately.
    pub seeding_only: bool,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Idle,
    Announcing,
    Leeching,
    Seeding,
    Stopping,
    Stopped,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionStats {
    pub uploaded: u64,
    pub downloaded: u64,
    pub left: u64,
    pub upload_bps: u64,
    pub download_bps: u64,
  pub interval_secs: u64,
  pub elapsed_secs: u64,
  pub started_at_unix: i64,
  pub last_announce_at: Option<i64>,
    pub next_announce_at: Option<i64>,
    pub last_tracker: Option<String>,
    pub last_response: Option<AnnounceResponse>,
    pub last_error: Option<String>,
    pub status: SessionStatus,
    pub announces_ok: u64,
    pub announces_failed: u64,
}

impl SessionStats {
    fn initial(cfg: &SessionConfig, total: u64, now_unix: i64) -> Self {
        let (downloaded, left) = if cfg.seeding_only {
            (total, 0)
        } else {
            (0, total)
        };
        Self {
            uploaded: 0,
            downloaded,
            left,
            upload_bps: cfg.upload_bps,
            download_bps: cfg.download_bps,
            interval_secs: cfg.interval_secs.max(15),
            elapsed_secs: 0,
            started_at_unix: now_unix,
            last_announce_at: None,
            next_announce_at: None,
            last_tracker: None,
            last_response: None,
            last_error: None,
            status: SessionStatus::Idle,
            announces_ok: 0,
            announces_failed: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionSnapshot {
    pub id: String,
    pub torrent: TorrentInfo,
    pub peer_id: String,
    pub stats: SessionStats,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LogEntry {
    Announce {
        tracker: String,
        event: String,
        uploaded: u64,
        downloaded: u64,
        left: u64,
        response: AnnounceResponse,
        at: i64,
    },
    AnnounceFailed {
        tracker: String,
        event: String,
        error: String,
        at: i64,
    },
}

#[derive(Clone, Serialize)]
pub struct SessionEvent {
    pub session_id: String,
    pub snapshot: SessionSnapshot,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log: Option<LogEntry>,
}

struct Session {
    config: SessionConfig,
    torrent: TorrentInfo,
    peer_id: [u8; 20],
    key: String,
    stats: SessionStats,
    started_at: Instant,
}

struct SessionHandle {
    stop: Arc<Notify>,
    state: Arc<Mutex<Session>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

#[derive(Default)]
pub struct SimRegistry {
    sessions: Mutex<HashMap<Uuid, SessionHandle>>,
    client: Mutex<Option<reqwest::Client>>,
}

impl SimRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    async fn http_client(&self) -> Result<reqwest::Client, TrackerError> {
        let mut guard = self.client.lock().await;
        if let Some(c) = guard.as_ref() {
            return Ok(c.clone());
        }
        let client = tracker::build_client(Duration::from_secs(30)).map_err(TrackerError::Http)?;
        *guard = Some(client.clone());
        Ok(client)
    }

    pub async fn list(&self) -> Vec<SessionSnapshot> {
        let sessions = self.sessions.lock().await;
        let mut out = Vec::with_capacity(sessions.len());
        for (id, handle) in sessions.iter() {
            let session = handle.state.lock().await;
            out.push(snapshot(*id, &session));
        }
        out
    }

    pub async fn start(
        &self,
        app: AppHandle,
        torrent: TorrentInfo,
        config: SessionConfig,
    ) -> Result<SessionSnapshot, String> {
    let client = self.http_client().await.map_err(|e| e.to_string())?;
    let peer_id = generate_peer_id();
    let key = generate_session_key();
    let stats = SessionStats::initial(&config, torrent.total_size, now_ts());

        let session = Session {
            config: config.clone(),
            torrent: torrent.clone(),
            peer_id,
            key: key.clone(),
            stats,
            started_at: Instant::now(),
        };
        let state = Arc::new(Mutex::new(session));
        let stop = Arc::new(Notify::new());
        let id = Uuid::new_v4();

        let snapshot = {
            let s = state.lock().await;
            snapshot(id, &s)
        };

        let task = tokio::spawn(run_session(id, state.clone(), stop.clone(), client, app));

        self.sessions.lock().await.insert(
            id,
            SessionHandle {
                stop,
                state,
                task: Some(task),
            },
        );

        Ok(snapshot)
    }

    pub async fn stop(&self, id: Uuid) -> Result<(), String> {
        let handle = {
            let mut sessions = self.sessions.lock().await;
            sessions.remove(&id)
        };
        let Some(mut handle) = handle else {
            return Err("unknown session".into());
        };
        handle.stop.notify_waiters();
        if let Some(task) = handle.task.take() {
            // Wait up to 35s for the final `stopped` announce; abort otherwise.
            match tokio::time::timeout(Duration::from_secs(35), task).await {
                Ok(_) => {}
                Err(_) => {
                    // Task didn't finish in time - it'll be dropped which aborts it.
                }
            }
        }
        Ok(())
    }

    pub async fn force_complete(&self, id: Uuid) -> Result<(), String> {
        let handle = {
            let sessions = self.sessions.lock().await;
            sessions.get(&id).map(|h| h.state.clone())
        };
        let Some(state) = handle else {
            return Err("unknown session".into());
        };
        let mut s = state.lock().await;
        let total = s.torrent.total_size;
        s.stats.downloaded = total;
        s.stats.left = 0;
        Ok(())
    }

    pub async fn update_config(&self, id: Uuid, config: SessionConfig) -> Result<(), String> {
        let handle = {
            let sessions = self.sessions.lock().await;
            sessions.get(&id).map(|h| h.state.clone())
        };
        let Some(state) = handle else {
            return Err("unknown session".into());
        };
        let mut s = state.lock().await;
        s.config.upload_bps = config.upload_bps;
        s.config.download_bps = config.download_bps;
        s.config.interval_secs = config.interval_secs;
        s.stats.upload_bps = config.upload_bps;
        s.stats.download_bps = config.download_bps;
        s.stats.interval_secs = config.interval_secs.max(15);
        Ok(())
    }
}

fn snapshot(id: Uuid, session: &Session) -> SessionSnapshot {
    SessionSnapshot {
        id: id.to_string(),
        torrent: session.torrent.clone(),
        peer_id: format_peer_id(&session.peer_id),
        stats: session.stats.clone(),
    }
}

async fn run_session(
    id: Uuid,
    state: Arc<Mutex<Session>>,
    stop: Arc<Notify>,
    client: reqwest::Client,
    app: AppHandle,
) {
    // --- 1. Initial `started` announce ----------------------------------------
    {
        let mut s = state.lock().await;
        s.stats.status = SessionStatus::Announcing;
    }
    emit(&app, id, &state, None).await;

    let initial = announce_once(&client, &state, AnnounceEvent::Started).await;
    apply_announce_result(&app, id, &state, AnnounceEvent::Started, initial).await;

    // --- 2. Main loop ---------------------------------------------------------
    let mut last_tick = Instant::now();
    let mut last_left = {
        let s = state.lock().await;
        s.stats.left
    };

    loop {
        let wait = {
            let s = state.lock().await;
            // Honor tracker min interval, but never sleep less than 15s or longer
            // than user-configured interval.
            let cfg = s.stats.interval_secs.max(15);
            let tracker_min = s
                .stats
                .last_response
                .as_ref()
                .and_then(|r| r.min_interval_secs)
                .unwrap_or(0);
            Duration::from_secs(cfg.max(tracker_min))
        };

        {
            let mut s = state.lock().await;
            s.stats.next_announce_at = Some(now_ts() + wait.as_secs() as i64);
        }
        emit(&app, id, &state, None).await;

        tokio::select! {
          _ = tokio::time::sleep(wait) => {}
          _ = stop.notified() => {
            // Send final `stopped` and exit.
            {
              let mut s = state.lock().await;
              s.stats.status = SessionStatus::Stopping;
            }
            emit(&app, id, &state, None).await;
            accumulate_stats(&state, &mut last_tick, &mut last_left).await;
            let res = announce_once(&client, &state, AnnounceEvent::Stopped).await;
            apply_announce_result(&app, id, &state, AnnounceEvent::Stopped, res).await;
            {
              let mut s = state.lock().await;
              s.stats.status = SessionStatus::Stopped;
            }
            emit(&app, id, &state, None).await;
            return;
          }
        }

        // --- 3. Accumulate fake bytes -------------------------------------------
        let just_completed = accumulate_stats(&state, &mut last_tick, &mut last_left).await;
        let event = if just_completed {
            AnnounceEvent::Completed
        } else {
            AnnounceEvent::None
        };

        let res = announce_once(&client, &state, event).await;
        apply_announce_result(&app, id, &state, event, res).await;
    }
}

/// Returns `true` when this tick is the one that flipped left → 0.
async fn accumulate_stats(
    state: &Arc<Mutex<Session>>,
    last_tick: &mut Instant,
    last_left: &mut u64,
) -> bool {
    let now = Instant::now();
    let elapsed = now.duration_since(*last_tick).as_secs_f64();
    *last_tick = now;

    let mut s = state.lock().await;
    let dl_delta = (s.config.download_bps as f64 * elapsed) as u64;
    let ul_delta = (s.config.upload_bps as f64 * elapsed) as u64;

    let total = s.torrent.total_size;
    if s.stats.left > 0 {
        let allowed_dl = dl_delta.min(s.stats.left);
        s.stats.downloaded = s.stats.downloaded.saturating_add(allowed_dl);
        s.stats.left = s.stats.left.saturating_sub(allowed_dl);
    } else {
        // Already seeding - keep downloaded pinned at total to avoid weirdness.
        s.stats.downloaded = total;
    }
    s.stats.uploaded = s.stats.uploaded.saturating_add(ul_delta);
    s.stats.elapsed_secs = s.started_at.elapsed().as_secs();

    let prev_left = *last_left;
    *last_left = s.stats.left;
    prev_left > 0 && s.stats.left == 0
}

async fn announce_once(
    client: &reqwest::Client,
    state: &Arc<Mutex<Session>>,
    event: AnnounceEvent,
) -> Result<(String, AnnounceResponse), (String, String)> {
    let (trackers, info_hash, peer_id, key, port, ua, uploaded, downloaded, left) = {
        let s = state.lock().await;
        (
            s.torrent.trackers.clone(),
            s.torrent.info_hash,
            s.peer_id,
            s.key.clone(),
            s.config.port.unwrap_or(DEFAULT_PORT),
            s.config
                .user_agent
                .clone()
                .unwrap_or_else(|| DEFAULT_USER_AGENT.to_string()),
            s.stats.uploaded,
            s.stats.downloaded,
            s.stats.left,
        )
    };

    let mut last_err: Option<(String, String)> = None;
    for tracker_url in &trackers {
        let req = AnnounceRequest {
            info_hash: &info_hash,
            peer_id: &peer_id,
            port,
            uploaded,
            downloaded,
            left,
            event,
            numwant: DEFAULT_NUMWANT,
            key: &key,
            user_agent: &ua,
        };
        match tracker::announce(client, tracker_url, &req).await {
            Ok(resp) => return Ok((tracker_url.clone(), resp)),
            Err(e) => last_err = Some((tracker_url.clone(), e.to_string())),
        }
    }
    Err(last_err.unwrap_or_else(|| (String::from("(none)"), String::from("no trackers"))))
}

async fn apply_announce_result(
    app: &AppHandle,
    id: Uuid,
    state: &Arc<Mutex<Session>>,
    event: AnnounceEvent,
    result: Result<(String, AnnounceResponse), (String, String)>,
) {
    let log_entry: LogEntry;
    match result {
        Ok((tracker, resp)) => {
            let mut s = state.lock().await;
            s.stats.last_tracker = Some(tracker.clone());
            s.stats.last_response = Some(resp.clone());
            s.stats.last_announce_at = Some(now_ts());
            s.stats.last_error = None;
            s.stats.announces_ok += 1;
            s.stats.status = if matches!(event, AnnounceEvent::Stopped) {
                SessionStatus::Stopped
            } else if s.stats.left == 0 {
                SessionStatus::Seeding
            } else {
                SessionStatus::Leeching
            };
            log_entry = LogEntry::Announce {
                tracker,
                event: event.as_str().to_string(),
                uploaded: s.stats.uploaded,
                downloaded: s.stats.downloaded,
                left: s.stats.left,
                response: resp,
                at: now_ts(),
            };
        }
        Err((tracker, err)) => {
            let mut s = state.lock().await;
            s.stats.last_error = Some(err.clone());
            s.stats.announces_failed += 1;
            s.stats.status = SessionStatus::Error;
            log_entry = LogEntry::AnnounceFailed {
                tracker,
                event: event.as_str().to_string(),
                error: err,
                at: now_ts(),
            };
        }
    }
    emit(app, id, state, Some(log_entry)).await;
}

async fn emit(app: &AppHandle, id: Uuid, state: &Arc<Mutex<Session>>, log: Option<LogEntry>) {
    let snapshot = {
        let s = state.lock().await;
        snapshot(id, &s)
    };
    let event = SessionEvent {
        session_id: id.to_string(),
        snapshot,
        log,
    };
    let _ = app.emit("seedr://session-update", event);
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Generate a qBittorrent-style 20-byte peer_id: `-qB4860-` + 12 random ascii.
fn generate_peer_id() -> [u8; 20] {
    const ALPHANUM: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    let mut id = [0u8; 20];
    id[..8].copy_from_slice(b"-qB4860-");
    for slot in id[8..].iter_mut() {
        *slot = ALPHANUM[rng.gen_range(0..ALPHANUM.len())];
    }
    id
}

/// 8 lowercase hex chars (matches what real clients send as `&key=`).
fn generate_session_key() -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut rng = rand::thread_rng();
    (0..8).map(|_| HEX[rng.gen_range(0..16)] as char).collect()
}

fn format_peer_id(id: &[u8; 20]) -> String {
    // Peer IDs are usually printable ascii for qB; fall back to escape if not.
    match std::str::from_utf8(id) {
        Ok(s) => s.to_string(),
        Err(_) => id.iter().map(|b| format!("{:02x}", b)).collect(),
    }
}
