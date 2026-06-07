//! Parse a `.torrent` file into a structured `TorrentInfo`.

use serde::Serialize;
use sha1::{Digest, Sha1};

use crate::bencode::{self, BencodeError};

#[derive(Debug, thiserror::Error)]
pub enum TorrentError {
    #[error("bencode parse failure: {0}")]
    Bencode(#[from] BencodeError),
    #[error("missing `info` dictionary")]
    MissingInfo,
    #[error("missing torrent name")]
    MissingName,
    #[error("malformed `files` entry: {0}")]
    MalformedFiles(&'static str),
    #[error("no tracker URLs found")]
    NoTracker,
}

#[derive(Debug, Clone, Serialize)]
pub struct TorrentFile {
    pub path: String,
    pub length: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TorrentInfo {
    pub name: String,
    /// Hex-encoded SHA-1 of the bencoded `info` dict.
    pub info_hash_hex: String,
    /// Raw 20-byte SHA-1 (kept for tracker URL encoding, hidden from JSON).
    #[serde(skip)]
    pub info_hash: [u8; 20],
    pub total_size: u64,
    pub piece_length: u64,
    pub piece_count: u64,
    pub is_private: bool,
    pub files: Vec<TorrentFile>,
    /// Flattened tracker URL list (announce + announce-list tiers).
    pub trackers: Vec<String>,
    pub comment: Option<String>,
    pub created_by: Option<String>,
    pub creation_date: Option<i64>,
}

pub fn parse(buf: &[u8]) -> Result<TorrentInfo, TorrentError> {
    let (root, info_range) = bencode::parse_torrent(buf)?;

    let info = root.get("info").ok_or(TorrentError::MissingInfo)?;
    let (info_start, info_end) = info_range.ok_or(TorrentError::MissingInfo)?;

    let mut hasher = Sha1::new();
    hasher.update(&buf[info_start..info_end]);
    let digest: [u8; 20] = hasher.finalize().into();

    let name = info
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or(TorrentError::MissingName)?;

    let piece_length = info
        .get("piece length")
        .and_then(|v| v.as_int())
        .unwrap_or(0)
        .max(0) as u64;

    let pieces_len = info
        .get("pieces")
        .and_then(|v| v.as_bytes())
        .map(|b| b.len())
        .unwrap_or(0);
    let piece_count = (pieces_len / 20) as u64;

    let is_private = info
        .get("private")
        .and_then(|v| v.as_int())
        .map(|i| i != 0)
        .unwrap_or(false);

    // File layout: single-file (`info.length`) or multi-file (`info.files`).
    let (total_size, files) = if let Some(length) = info.get("length").and_then(|v| v.as_int()) {
        let l = length.max(0) as u64;
        (
            l,
            vec![TorrentFile {
                path: name.clone(),
                length: l,
            }],
        )
    } else if let Some(files) = info.get("files").and_then(|v| v.as_list()) {
        let mut total: u64 = 0;
        let mut out = Vec::with_capacity(files.len());
        for entry in files {
            let len = entry
                .get("length")
                .and_then(|v| v.as_int())
                .ok_or(TorrentError::MalformedFiles("missing length"))?
                .max(0) as u64;
            let path_parts = entry
                .get("path")
                .and_then(|v| v.as_list())
                .ok_or(TorrentError::MalformedFiles("missing path"))?;
            let mut segments = Vec::with_capacity(path_parts.len());
            for seg in path_parts {
                let s = seg
                    .as_str()
                    .ok_or(TorrentError::MalformedFiles("non-utf8 path"))?;
                segments.push(s.to_string());
            }
            total = total.saturating_add(len);
            out.push(TorrentFile {
                path: segments.join("/"),
                length: len,
            });
        }
        (total, out)
    } else {
        return Err(TorrentError::MalformedFiles("no length or files entry"));
    };

    let mut trackers: Vec<String> = Vec::new();
    let push_unique = |trackers: &mut Vec<String>, url: String| {
        if !trackers.iter().any(|u| u == &url) {
            trackers.push(url);
        }
    };

    // `announce-list` (BEP-12) wins ordering, but `announce` MUST also be tried.
    if let Some(list) = root.get("announce-list").and_then(|v| v.as_list()) {
        for tier in list {
            if let Some(urls) = tier.as_list() {
                for u in urls {
                    if let Some(s) = u.as_str() {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            push_unique(&mut trackers, trimmed.to_string());
                        }
                    }
                }
            }
        }
    }
    if let Some(a) = root.get("announce").and_then(|v| v.as_str()) {
        let trimmed = a.trim();
        if !trimmed.is_empty() {
            push_unique(&mut trackers, trimmed.to_string());
        }
    }

    if trackers.is_empty() {
        return Err(TorrentError::NoTracker);
    }

    let comment = root
        .get("comment")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let created_by = root
        .get("created by")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let creation_date = root.get("creation date").and_then(|v| v.as_int());

    Ok(TorrentInfo {
        name,
        info_hash_hex: hex_encode(&digest),
        info_hash: digest,
        total_size,
        piece_length,
        piece_count,
        is_private,
        files,
        trackers,
        comment,
        created_by,
        creation_date,
    })
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}
