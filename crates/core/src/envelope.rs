use serde::{Deserialize, Serialize};

/// Format marker stored inside encrypted `notes.json` files protected by Windows DPAPI.
pub const DPAPI_ENVELOPE_FORMAT: &str = "rinotes-dpapi-v1";

/// Versioned JSON envelope wrapping DPAPI-protected `notes.json` bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedNotesEnvelope {
    pub format: String,
    pub data: String,
}

#[derive(Debug, Deserialize)]
struct FormatProbe {
    #[serde(default)]
    format: String,
}

/// Encodes raw bytes to standard Base64 with `=` padding (RFC 4648) without external dependencies.
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let (chunks, remainder) = input.as_chunks::<3>();
    for chunk in chunks {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        out.push(TABLE[(n & 0x3F) as usize] as char);
    }
    match remainder {
        [a] => {
            let n = u32::from(*a) << 16;
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push('=');
            out.push('=');
        }
        [a, b] => {
            let n = (u32::from(*a) << 16) | (u32::from(*b) << 8);
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

fn decode_val(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes standard Base64 with `=` padding (ignoring ASCII whitespace).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    if !cleaned.len().is_multiple_of(4) {
        return Err("Độ dài dữ liệu Base64 không hợp lệ.".to_string());
    }
    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    let (chunks, _) = cleaned.as_chunks::<4>();
    let total_chunks = chunks.len();
    for (idx, chunk) in chunks.iter().enumerate() {
        let is_last = idx + 1 == total_chunks;
        let pad_count = chunk.iter().rev().take_while(|&&b| b == b'=').count();
        if pad_count > 2
            || (pad_count > 0 && !is_last)
            || chunk[..4 - pad_count].contains(&b'=')
        {
            return Err("Dữ liệu Base64 có phần đệm không hợp lệ.".to_string());
        }
        let v0 = decode_val(chunk[0]).ok_or_else(|| "Ký tự Base64 không hợp lệ.".to_string())?;
        let v1 = decode_val(chunk[1]).ok_or_else(|| "Ký tự Base64 không hợp lệ.".to_string())?;
        let v2 = if chunk[2] == b'=' {
            0
        } else {
            decode_val(chunk[2]).ok_or_else(|| "Ký tự Base64 không hợp lệ.".to_string())?
        };
        let v3 = if chunk[3] == b'=' {
            0
        } else {
            decode_val(chunk[3]).ok_or_else(|| "Ký tự Base64 không hợp lệ.".to_string())?
        };
        let n = (u32::from(v0) << 18) | (u32::from(v1) << 12) | (u32::from(v2) << 6) | u32::from(v3);
        out.push(((n >> 16) & 0xFF) as u8);
        if pad_count < 2 {
            out.push(((n >> 8) & 0xFF) as u8);
        }
        if pad_count == 0 {
            out.push((n & 0xFF) as u8);
        }
    }
    Ok(out)
}

/// Serializes DPAPI ciphertext bytes into a pretty JSON envelope.
pub fn encode_dpapi_envelope(ciphertext: &[u8]) -> Result<Vec<u8>, serde_json::Error> {
    let env = EncryptedNotesEnvelope {
        format: DPAPI_ENVELOPE_FORMAT.to_string(),
        data: base64_encode(ciphertext),
    };
    serde_json::to_vec_pretty(&env)
}

/// Detects whether `bytes` represent a `rinotes-dpapi-v1` envelope.
///
/// Returns `None` for plaintext or non-envelope JSON so callers keep normal plaintext recovery.
/// Returns `Some(Err(..))` if the file declares `rinotes-dpapi-v1` but is malformed, preventing
/// silent overwrite of an encrypted file.
pub fn try_parse_dpapi_envelope(bytes: &[u8]) -> Option<Result<Vec<u8>, String>> {
    let probe: FormatProbe = serde_json::from_slice(bytes).ok()?;
    if probe.format != DPAPI_ENVELOPE_FORMAT {
        return None;
    }
    let env: EncryptedNotesEnvelope = match serde_json::from_slice(bytes) {
        Ok(env) => env,
        Err(err) => {
            return Some(Err(format!(
                "Tệp ghi chú mã hóa không đúng cấu trúc ({err})."
            )));
        }
    };
    Some(base64_decode(&env.data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors_and_rejects_bad_input() {
        for (raw, enc) in [
            (b"".as_slice(), ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64_encode(raw), enc);
            assert_eq!(base64_decode(enc).expect("valid b64"), raw);
        }
        assert_eq!(base64_decode("Zm9v\nYmFy").expect("whitespace ok"), b"foobar");
        assert!(base64_decode("abc").is_err());
        assert!(base64_decode("ab=c").is_err());
        assert!(base64_decode("!!!!").is_err());
    }

    #[test]
    fn dpapi_envelope_roundtrip_and_plaintext_detection() {
        let plain = br#"{"schema_version": 1, "notes": []}"#;
        assert!(try_parse_dpapi_envelope(plain).is_none());
        assert!(try_parse_dpapi_envelope(b"not json").is_none());

        let ciphertext = b"\x01\x02\x03dpapi-secret\xff";
        let encoded = encode_dpapi_envelope(ciphertext).expect("encode envelope");
        assert_eq!(
            try_parse_dpapi_envelope(&encoded),
            Some(Ok(ciphertext.to_vec()))
        );

        let broken = br#"{"format": "rinotes-dpapi-v1", "data": "bad!"}"#;
        assert!(matches!(try_parse_dpapi_envelope(broken), Some(Err(_))));
    }
}
