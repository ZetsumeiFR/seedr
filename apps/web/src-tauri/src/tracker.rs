//! HTTP/HTTPS tracker client (BEP-3 + BEP-23 compact peers).
//!
//! Sends `announce` requests that mimic the wire format of mainstream clients
//! (qBittorrent flavor by default). Only HTTP(S) trackers are supported here:
//! UDP trackers (BEP-15) would need a separate UDP socket implementation.

use std::time::Duration;

use serde::Serialize;

use crate::bencode::{self, BencodeError, Value};

#[derive(Debug, thiserror::Error)]
pub enum TrackerError {
    #[error("unsupported tracker scheme: {0}")]
    UnsupportedScheme(String),
    #[error("http request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("tracker returned non-bencode response: {0}")]
    Bencode(#[from] BencodeError),
    #[error("tracker failure: {0}")]
    Failure(String),
    #[error("invalid tracker url: {0}")]
    InvalidUrl(String),
}

#[derive(Debug, Clone, Copy)]
pub enum AnnounceEvent {
    Started,
    Stopped,
    Completed,
    /// Periodic refresh, no event parameter in the request.
    None,
}

impl AnnounceEvent {
    fn as_param(&self) -> Option<&'static str> {
        match self {
            Self::Started => Some("started"),
            Self::Stopped => Some("stopped"),
            Self::Completed => Some("completed"),
            Self::None => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Started => "started",
            Self::Stopped => "stopped",
            Self::Completed => "completed",
            Self::None => "update",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnnounceRequest<'a> {
    pub info_hash: &'a [u8; 20],
    pub peer_id: &'a [u8; 20],
    pub port: u16,
    pub uploaded: u64,
    pub downloaded: u64,
    pub left: u64,
    pub event: AnnounceEvent,
    pub numwant: u32,
    pub key: &'a str,
    pub user_agent: &'a str,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnnounceResponse {
    pub interval_secs: u64,
    pub min_interval_secs: Option<u64>,
    pub seeders: Option<u64>,
    pub leechers: Option<u64>,
    pub peer_count: u64,
    pub warning: Option<String>,
    pub tracker_id: Option<String>,
}

pub async fn announce(
    client: &reqwest::Client,
    tracker_url: &str,
    req: &AnnounceRequest<'_>,
) -> Result<AnnounceResponse, TrackerError> {
    let scheme_end = tracker_url.find("://").unwrap_or(0);
    let scheme = &tracker_url[..scheme_end].to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(TrackerError::UnsupportedScheme(scheme.clone()));
    }

    let url = build_announce_url(tracker_url, req)?;
    let resp = client
        .get(url)
        .header("User-Agent", req.user_agent)
        .header("Accept-Encoding", "gzip")
        .send()
        .await?
        .error_for_status()?;
    let bytes = resp.bytes().await?;
    parse_response(&bytes)
}

fn build_announce_url(
    tracker_url: &str,
    req: &AnnounceRequest<'_>,
) -> Result<String, TrackerError> {
    // Manual query-string construction: `info_hash` and `peer_id` are raw
    // bytes, NOT utf-8 - reqwest's url builder would mangle them.
    let separator = if tracker_url.contains('?') { '&' } else { '?' };
    let mut url = String::with_capacity(tracker_url.len() + 256);
    url.push_str(tracker_url);
    url.push(separator);

    url.push_str("info_hash=");
    url.push_str(&urlencode_bytes(req.info_hash));
    url.push_str("&peer_id=");
    url.push_str(&urlencode_bytes(req.peer_id));

    // Standard textual fields.
    url.push_str(&format!("&port={}", req.port));
    url.push_str(&format!("&uploaded={}", req.uploaded));
    url.push_str(&format!("&downloaded={}", req.downloaded));
    url.push_str(&format!("&left={}", req.left));
    url.push_str("&compact=1");
    url.push_str("&no_peer_id=1");
    url.push_str("&supportcrypto=1");
    url.push_str(&format!("&numwant={}", req.numwant));
    url.push_str("&key=");
    url.push_str(req.key);

    if let Some(ev) = req.event.as_param() {
        url.push_str("&event=");
        url.push_str(ev);
    }

    if url.len() > 4096 {
        return Err(TrackerError::InvalidUrl("URL too long".into()));
    }
    Ok(url)
}

/// Percent-encode raw bytes per the BitTorrent spec (everything except
/// unreserved chars gets `%xx`, including non-printables).
fn urlencode_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for &b in bytes {
        let unreserved = matches!(b,
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{:02X}", b));
        }
    }
    out
}

fn parse_response(buf: &[u8]) -> Result<AnnounceResponse, TrackerError> {
    let (root, _) = bencode::parse_torrent(buf)?;

    if let Some(reason) = root.get("failure reason").and_then(|v| v.as_str()) {
        return Err(TrackerError::Failure(reason.to_string()));
    }

    let interval_secs = root
        .get("interval")
        .and_then(|v| v.as_int())
        .filter(|i| *i > 0)
        .map(|i| i as u64)
        .unwrap_or(1800);

    let min_interval_secs = root
        .get("min interval")
        .and_then(|v| v.as_int())
        .filter(|i| *i > 0)
        .map(|i| i as u64);

    let seeders = root
        .get("complete")
        .and_then(|v| v.as_int())
        .map(|i| i.max(0) as u64);
    let leechers = root
        .get("incomplete")
        .and_then(|v| v.as_int())
        .map(|i| i.max(0) as u64);

    let peer_count = match root.get("peers") {
        Some(Value::Bytes(b)) => (b.len() / 6) as u64,
        Some(Value::List(l)) => l.len() as u64,
        _ => 0,
    };

    let warning = root
        .get("warning message")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let tracker_id = root
        .get("tracker id")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    Ok(AnnounceResponse {
        interval_secs,
        min_interval_secs,
        seeders,
        leechers,
        peer_count,
        warning,
        tracker_id,
    })
}

pub fn build_client(timeout: Duration) -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(10))
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urlencodes_binary_bytes() {
        let bytes: [u8; 4] = [0x00, 0xff, b'a', b' '];
        assert_eq!(urlencode_bytes(&bytes), "%00%FFa%20");
    }

    #[test]
    fn handles_existing_querystring() {
        let info_hash = [0u8; 20];
        let peer_id = *b"-qB4860-aaaaaaaaaaaa";
        let req = AnnounceRequest {
            info_hash: &info_hash,
            peer_id: &peer_id,
            port: 6881,
            uploaded: 0,
            downloaded: 0,
            left: 100,
            event: AnnounceEvent::Started,
            numwant: 200,
            key: "abcd1234",
            user_agent: "test",
        };
        let url = build_announce_url("http://t.example/announce?passkey=xyz", &req).unwrap();
        assert!(url.starts_with("http://t.example/announce?passkey=xyz&info_hash="));
        assert!(url.contains("&event=started"));
    }

    #[test]
    fn parses_compact_peers_response() {
        // 2 compact peers (6 bytes each) + interval 1800.
        let body = b"d8:completei7e10:incompletei3e8:intervali1800e5:peers12:\x01\x02\x03\x04\x1a\xe1\x05\x06\x07\x08\x1a\xe1e";
        let resp = parse_response(body).unwrap();
        assert_eq!(resp.interval_secs, 1800);
        assert_eq!(resp.seeders, Some(7));
        assert_eq!(resp.leechers, Some(3));
        assert_eq!(resp.peer_count, 2);
    }
}
