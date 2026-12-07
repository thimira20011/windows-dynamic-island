//! Pure offline text transformation and analysis utilities.

use std::collections::BTreeSet;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{IslandError, Result};

/// Supported offline text transformation operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TextTransformKind {
    Upper,
    Lower,
    Title,
    CamelCase,
    SnakeCase,
    KebabCase,
    TrimClean,
    SortDedupLines,
    JsonPretty,
    JsonMinify,
    UrlEncode,
    UrlDecode,
    Base64Encode,
    Base64Decode,
    Sha256Hex,
}

/// Live counts returned alongside Text Tools input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextStats {
    pub chars: usize,
    pub words: usize,
    pub lines: usize,
    pub bytes: usize,
}

/// Computes character, word, line, and UTF-8 byte counts.
#[must_use]
pub fn analyze_text(input: &str) -> TextStats {
    TextStats {
        chars: input.chars().count(),
        words: input.split_whitespace().count(),
        lines: if input.is_empty() {
            0
        } else {
            input.lines().count()
        },
        bytes: input.len(),
    }
}

/// Executes an offline text transformation.
///
/// # Errors
///
/// Returns [`IslandError::InvalidInput`] if JSON, URL, or Base64 decoding fails.
pub fn transform_text(input: &str, kind: TextTransformKind) -> Result<String> {
    match kind {
        TextTransformKind::Upper => Ok(input.to_uppercase()),
        TextTransformKind::Lower => Ok(input.to_lowercase()),
        TextTransformKind::Title => Ok(to_title_case(input)),
        TextTransformKind::CamelCase => Ok(to_camel_case(input)),
        TextTransformKind::SnakeCase => Ok(split_words(input).join("_")),
        TextTransformKind::KebabCase => Ok(split_words(input).join("-")),
        TextTransformKind::TrimClean => Ok(input
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")),
        TextTransformKind::SortDedupLines => {
            let unique: BTreeSet<&str> = input
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            Ok(unique.into_iter().collect::<Vec<_>>().join("\n"))
        }
        TextTransformKind::JsonPretty => {
            let val: serde_json::Value = serde_json::from_str(input)?;
            Ok(serde_json::to_string_pretty(&val)?)
        }
        TextTransformKind::JsonMinify => {
            let val: serde_json::Value = serde_json::from_str(input)?;
            Ok(serde_json::to_string(&val)?)
        }
        TextTransformKind::UrlEncode => Ok(percent_encode(input)),
        TextTransformKind::UrlDecode => percent_decode(input),
        TextTransformKind::Base64Encode => {
            Ok(base64::engine::general_purpose::STANDARD.encode(input.as_bytes()))
        }
        TextTransformKind::Base64Decode => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(input.trim())
                .map_err(|e| IslandError::InvalidInput(format!("invalid base64: {e}")))?;
            String::from_utf8(bytes)
                .map_err(|e| IslandError::InvalidInput(format!("decoded bytes are not utf-8: {e}")))
        }
        TextTransformKind::Sha256Hex => {
            let digest = Sha256::digest(input.as_bytes());
            let mut hex = String::with_capacity(64);
            for byte in digest {
                use std::fmt::Write as _;
                let _ = write!(&mut hex, "{byte:02x}");
            }
            Ok(hex)
        }
    }
}

fn to_title_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut capitalize_next = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if capitalize_next {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
                capitalize_next = false;
            } else {
                for lo in ch.to_lowercase() {
                    out.push(lo);
                }
            }
        } else {
            out.push(ch);
            capitalize_next = true;
        }
    }
    out
}

fn split_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut prev_lower = false;

    for ch in input.chars() {
        if ch.is_alphanumeric() {
            if ch.is_uppercase() && prev_lower && !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            for lo in ch.to_lowercase() {
                current.push(lo);
            }
            prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
        } else {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            prev_lower = false;
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn to_camel_case(input: &str) -> String {
    let words = split_words(input);
    let mut out = String::with_capacity(input.len());
    for (idx, word) in words.into_iter().enumerate() {
        if idx == 0 {
            out.push_str(&word);
        } else {
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                for up in first.to_uppercase() {
                    out.push(up);
                }
                out.push_str(chars.as_str());
            }
        }
    }
    out
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

fn percent_decode(input: &str) -> Result<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(IslandError::InvalidInput("truncated percent escape".into()));
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3])
                .map_err(|_| IslandError::InvalidInput("invalid percent escape".into()))?;
            let val = u8::from_str_radix(hex, 16)
                .map_err(|_| IslandError::InvalidInput("invalid hex escape".into()))?;
            out.push(val);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out)
        .map_err(|e| IslandError::InvalidInput(format!("invalid utf-8 after url decode: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_and_codec_transforms_work() -> Result<()> {
        assert_eq!(
            transform_text("helloWorld_test", TextTransformKind::SnakeCase)?,
            "hello_world_test"
        );
        assert_eq!(
            transform_text("hello_world_test", TextTransformKind::CamelCase)?,
            "helloWorldTest"
        );
        assert_eq!(
            transform_text("{\"a\":1}", TextTransformKind::JsonPretty)?,
            "{\n  \"a\": 1\n}"
        );
        let b64 = transform_text("island", TextTransformKind::Base64Encode)?;
        assert_eq!(
            transform_text(&b64, TextTransformKind::Base64Decode)?,
            "island"
        );
        let enc = transform_text("hello world!", TextTransformKind::UrlEncode)?;
        assert_eq!(
            transform_text(&enc, TextTransformKind::UrlDecode)?,
            "hello world!"
        );
        assert_eq!(
            transform_text("abc", TextTransformKind::Sha256Hex)?,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        Ok(())
    }
}
