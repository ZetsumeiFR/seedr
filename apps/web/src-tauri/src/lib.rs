mod bencode;
mod simulation;
mod torrent;
mod tracker;

use std::str::FromStr;

use tauri::{Manager, State};
use uuid::Uuid;

use simulation::{SessionConfig, SessionSnapshot, SimRegistry};
use torrent::TorrentInfo;

#[tauri::command]
fn parse_torrent_bytes(bytes: Vec<u8>) -> Result<TorrentInfo, String> {
  torrent::parse(&bytes).map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_session(
  app: tauri::AppHandle,
  registry: State<'_, SimRegistry>,
  torrent_bytes: Vec<u8>,
  config: SessionConfig,
) -> Result<SessionSnapshot, String> {
  // Re-parse server-side: TorrentInfo carries a binary `info_hash` that can't
  // safely round-trip through JSON. Parsing twice is microseconds.
  let info = torrent::parse(&torrent_bytes).map_err(|e| e.to_string())?;
  registry.start(app, info, config).await
}

#[tauri::command]
async fn stop_session(
  registry: State<'_, SimRegistry>,
  session_id: String,
) -> Result<(), String> {
  let id = Uuid::from_str(&session_id).map_err(|e| e.to_string())?;
  registry.stop(id).await
}

#[tauri::command]
async fn force_complete(
  registry: State<'_, SimRegistry>,
  session_id: String,
) -> Result<(), String> {
  let id = Uuid::from_str(&session_id).map_err(|e| e.to_string())?;
  registry.force_complete(id).await
}

#[tauri::command]
async fn update_session_config(
  registry: State<'_, SimRegistry>,
  session_id: String,
  config: SessionConfig,
) -> Result<(), String> {
  let id = Uuid::from_str(&session_id).map_err(|e| e.to_string())?;
  registry.update_config(id, config).await
}

#[tauri::command]
async fn list_sessions(registry: State<'_, SimRegistry>) -> Result<Vec<SessionSnapshot>, String> {
  Ok(registry.list().await)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  tauri::Builder::default()
    .setup(|app| {
      if cfg!(debug_assertions) {
        app.handle().plugin(
          tauri_plugin_log::Builder::default()
            .level(log::LevelFilter::Info)
            .build(),
        )?;
      }
      app.manage(SimRegistry::new());
      Ok(())
    })
    .invoke_handler(tauri::generate_handler![
      parse_torrent_bytes,
      start_session,
      stop_session,
      force_complete,
      update_session_config,
      list_sessions,
    ])
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}
