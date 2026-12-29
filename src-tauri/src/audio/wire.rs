//! The few messages of Spotify's collection service that librespot has no types for, by hand.


pub(super) fn encode_proto_varint(buf: &mut Vec<u8>, mut v: u64) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            buf.push(byte);
            break;
        }
        buf.push(byte | 0x80);
    }
}

pub(super) fn encode_proto_string(buf: &mut Vec<u8>, field_num: u32, s: &str) {
    if s.is_empty() {
        return;
    }
    encode_proto_varint(buf, (u64::from(field_num) << 3) | 2);
    encode_proto_varint(buf, s.len() as u64);
    buf.extend_from_slice(s.as_bytes());
}

pub(super) fn encode_proto_int32(buf: &mut Vec<u8>, field_num: u32, v: i32) {
    if v == 0 {
        return;
    }
    encode_proto_varint(buf, u64::from(field_num) << 3);
    encode_proto_varint(buf, v as u64);
}

pub(super) fn read_proto_varint(bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    while *pos < bytes.len() && shift < 64 {
        let b = bytes[*pos];
        *pos += 1;
        result |= u64::from(b & 0x7f) << shift;
        if (b & 0x80) == 0 {
            return Some(result);
        }
        shift += 7;
    }
    None
}

pub(super) fn skip_proto_field(bytes: &[u8], pos: &mut usize, wire_type: u64) -> bool {
    match wire_type {
        0 => read_proto_varint(bytes, pos).is_some(),
        1 => match pos.checked_add(8) {
            Some(end) if end <= bytes.len() => {
                *pos = end;
                true
            }
            _ => false,
        },
        2 => {
            let Some(raw_len) = read_proto_varint(bytes, pos) else {
                return false;
            };
            let Ok(len) = usize::try_from(raw_len) else {
                return false;
            };
            match pos.checked_add(len) {
                Some(end) if end <= bytes.len() => {
                    *pos = end;
                    true
                }
                _ => false,
            }
        }
        5 => match pos.checked_add(4) {
            Some(end) if end <= bytes.len() => {
                *pos = end;
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// Decodes `spotify.collection.proto.v2.PageResponse` extracting non-removed `CollectionItem.uri`
/// values and optional `next_page_token` (field 2).
pub(super) fn decode_collection_page(bytes: &[u8]) -> (Vec<String>, Option<String>) {
    let mut uris = Vec::new();
    let mut next_page_token: Option<String> = None;
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(tag) = read_proto_varint(bytes, &mut pos) else {
            break;
        };
        let field_num = tag >> 3;
        let wire_type = tag & 0x7;
        match (field_num, wire_type) {
            (1, 2) => {
                let Some(raw_len) = read_proto_varint(bytes, &mut pos) else {
                    break;
                };
                let Ok(len) = usize::try_from(raw_len) else {
                    break;
                };
                let Some(end) = pos.checked_add(len) else {
                    break;
                };
                if end > bytes.len() {
                    break;
                }
                let item_bytes = &bytes[pos..end];
                pos = end;
                if let Some(uri) = decode_collection_item_uri(item_bytes) {
                    uris.push(uri);
                }
            }
            (2, 2) => {
                let Some(raw_len) = read_proto_varint(bytes, &mut pos) else {
                    break;
                };
                let Ok(len) = usize::try_from(raw_len) else {
                    break;
                };
                let Some(end) = pos.checked_add(len) else {
                    break;
                };
                if end > bytes.len() {
                    break;
                }
                if let Ok(token) = std::str::from_utf8(&bytes[pos..end]) {
                    if !token.is_empty() {
                        next_page_token = Some(token.to_string());
                    }
                }
                pos = end;
            }
            _ => {
                if !skip_proto_field(bytes, &mut pos, wire_type) {
                    break;
                }
            }
        }
    }
    (uris, next_page_token)
}

pub(super) fn decode_collection_item_uri(bytes: &[u8]) -> Option<String> {
    let mut uri: Option<String> = None;
    let mut is_removed = false;
    let mut pos = 0usize;
    while pos < bytes.len() {
        let tag = read_proto_varint(bytes, &mut pos)?;
        let field_num = tag >> 3;
        let wire_type = tag & 0x7;
        match (field_num, wire_type) {
            (1, 2) => {
                let raw_len = read_proto_varint(bytes, &mut pos)?;
                let len = usize::try_from(raw_len).ok()?;
                let end = pos.checked_add(len)?;
                if end > bytes.len() {
                    return None;
                }
                if let Ok(s) = std::str::from_utf8(&bytes[pos..end]) {
                    uri = Some(s.to_string());
                }
                pos = end;
            }
            (3, 0) => {
                is_removed = read_proto_varint(bytes, &mut pos)? != 0;
            }
            _ => {
                if !skip_proto_field(bytes, &mut pos, wire_type) {
                    break;
                }
            }
        }
    }
    if is_removed {
        None
    } else {
        uri.filter(|u| !u.is_empty())
    }
}
