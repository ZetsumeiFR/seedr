//! Minimal bencode parser tailored for .torrent files.
//!
//! Tracks the byte range of nested values so we can recover the exact raw
//! bytes of the `info` dictionary (required for SHA-1 info_hash) without
//! re-encoding (which would break for unknown extension keys).

use std::collections::BTreeMap;

#[derive(Debug, thiserror::Error)]
pub enum BencodeError {
    #[error("unexpected end of input")]
    Eof,
    #[error("invalid integer at offset {0}")]
    InvalidInt(usize),
    #[error("invalid string length at offset {0}")]
    InvalidLen(usize),
    #[error("invalid token {0:?} at offset {1}")]
    InvalidToken(u8, usize),
    #[error("non-string dict key at offset {0}")]
    NonStringKey(usize),
}

#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<Value>),
    // BTreeMap keeps the keys sorted, matching the bencode spec invariant.
    Dict(BTreeMap<Vec<u8>, Value>),
}

impl Value {
    pub fn as_int(&self) -> Option<i64> {
        if let Value::Int(i) = self {
            Some(*i)
        } else {
            None
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        if let Value::Bytes(b) = self {
            Some(b)
        } else {
            None
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        self.as_bytes().and_then(|b| std::str::from_utf8(b).ok())
    }

    pub fn as_list(&self) -> Option<&[Value]> {
        if let Value::List(l) = self {
            Some(l)
        } else {
            None
        }
    }

    pub fn as_dict(&self) -> Option<&BTreeMap<Vec<u8>, Value>> {
        if let Value::Dict(d) = self {
            Some(d)
        } else {
            None
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_dict().and_then(|d| d.get(key.as_bytes()))
    }
}

struct Parser<'a> {
    buf: &'a [u8],
    pos: usize,
    // (start, end) byte range of the `info` dict at the top level (1-deep).
    info_range: Option<(usize, usize)>,
}

impl<'a> Parser<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self {
            buf,
            pos: 0,
            info_range: None,
        }
    }

    fn peek(&self) -> Result<u8, BencodeError> {
        self.buf.get(self.pos).copied().ok_or(BencodeError::Eof)
    }

    fn bump(&mut self) -> Result<u8, BencodeError> {
        let b = self.peek()?;
        self.pos += 1;
        Ok(b)
    }

    fn parse_value(&mut self) -> Result<Value, BencodeError> {
        match self.peek()? {
            b'i' => self.parse_int(),
            b'l' => self.parse_list(),
            b'd' => self.parse_dict(false),
            b'0'..=b'9' => self.parse_bytes().map(Value::Bytes),
            other => Err(BencodeError::InvalidToken(other, self.pos)),
        }
    }

    fn parse_int(&mut self) -> Result<Value, BencodeError> {
        let start = self.pos;
        self.bump()?; // 'i'
        let mut end = self.pos;
        while end < self.buf.len() && self.buf[end] != b'e' {
            end += 1;
        }
        if end >= self.buf.len() {
            return Err(BencodeError::Eof);
        }
        let raw = std::str::from_utf8(&self.buf[self.pos..end])
            .map_err(|_| BencodeError::InvalidInt(start))?;
        let n: i64 = raw.parse().map_err(|_| BencodeError::InvalidInt(start))?;
        self.pos = end + 1;
        Ok(Value::Int(n))
    }

    fn parse_bytes(&mut self) -> Result<Vec<u8>, BencodeError> {
        let start = self.pos;
        let mut colon = start;
        while colon < self.buf.len() && self.buf[colon] != b':' {
            colon += 1;
        }
        if colon >= self.buf.len() {
            return Err(BencodeError::Eof);
        }
        let len: usize = std::str::from_utf8(&self.buf[start..colon])
            .map_err(|_| BencodeError::InvalidLen(start))?
            .parse()
            .map_err(|_| BencodeError::InvalidLen(start))?;
        let data_start = colon + 1;
        let data_end = data_start
            .checked_add(len)
            .ok_or(BencodeError::InvalidLen(start))?;
        if data_end > self.buf.len() {
            return Err(BencodeError::Eof);
        }
        self.pos = data_end;
        Ok(self.buf[data_start..data_end].to_vec())
    }

    fn parse_list(&mut self) -> Result<Value, BencodeError> {
        self.bump()?; // 'l'
        let mut items = Vec::new();
        while self.peek()? != b'e' {
            items.push(self.parse_value()?);
        }
        self.bump()?; // 'e'
        Ok(Value::List(items))
    }

    fn parse_dict(&mut self, top_level: bool) -> Result<Value, BencodeError> {
        self.bump()?; // 'd'
        let mut map = BTreeMap::new();
        loop {
            if self.peek()? == b'e' {
                self.bump()?;
                return Ok(Value::Dict(map));
            }
            if !matches!(self.peek()?, b'0'..=b'9') {
                return Err(BencodeError::NonStringKey(self.pos));
            }
            let key = self.parse_bytes()?;
            let value_start = self.pos;
            let value = self.parse_value()?;
            let value_end = self.pos;
            if top_level && key == b"info" && self.info_range.is_none() {
                self.info_range = Some((value_start, value_end));
            }
            map.insert(key, value);
        }
    }
}

/// Parse a torrent file. Returns the root value and, when present, the raw
/// byte range of the `info` dictionary inside the buffer.
pub fn parse_torrent(buf: &[u8]) -> Result<(Value, Option<(usize, usize)>), BencodeError> {
    let mut p = Parser::new(buf);
    // .torrent files always start with a dict.
    if p.peek()? != b'd' {
        return Err(BencodeError::InvalidToken(p.peek()?, 0));
    }
    let root = p.parse_dict(true)?;
    Ok((root, p.info_range))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_types() {
        let (root, info_range) = parse_torrent(b"d4:infod6:lengthi42ee5:hello5:worlde").unwrap();
        assert_eq!(root.get("hello").unwrap().as_str(), Some("world"));
        assert_eq!(
            root.get("info").unwrap().get("length").unwrap().as_int(),
            Some(42)
        );
        assert!(info_range.is_some());
    }

    #[test]
    fn info_range_extracts_exact_bytes() {
        let buf = b"d4:infod6:lengthi3ee8:announce3:foo7:privatei0ee";
        let (_, range) = parse_torrent(buf).unwrap();
        let (s, e) = range.unwrap();
        // The captured slice MUST be a valid bencoded dict on its own.
        assert_eq!(&buf[s..e], b"d6:lengthi3ee");
    }
}
