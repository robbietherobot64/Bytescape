//! TID (Timestamp Identifier) generation for AT Protocol.
//!
//! A TID is a 13-character string encoding a timestamp and clock identifier.
//! Characters use a custom base32 alphabet (no vowels to avoid words):
//! `234567abcdefghijklmnopqrstuvwxyz`
//!
//! Layout: 11 chars timestamp (milliseconds since epoch, 55 bits) +
//!         2 chars clock identifier (10 bits, 0-1023).

use std::sync::atomic::{AtomicU16, Ordering};

/// Custom base32 alphabet for TIDs (no vowels).
const TID_ALPHABET: &[u8; 32] = b"234567abcdefghijklmnopqrstuvwxyz";

/// Global clock counter for TID uniqueness within the same millisecond.
static CLOCK: AtomicU16 = AtomicU16::new(0);

/// Generate a new TID.
///
/// Uses the current time in milliseconds since epoch as the timestamp,
/// and an atomic counter for the clock identifier.
pub fn generate_tid() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system time before UNIX epoch");
    let millis = now.as_millis() as u64;
    let clock = CLOCK.fetch_add(1, Ordering::Relaxed) % 1024;
    encode_tid(millis, clock)
}

/// Encode a timestamp (ms) and clock identifier as a TID.
///
/// 11 chars for timestamp (55 bits) + 2 chars for clock (10 bits).
fn encode_tid(millis: u64, clock: u16) -> String {
    let mut result = Vec::with_capacity(13);

    // Timestamp: 11 characters (55 bits), big-endian (MSB first)
    for i in (0..11).rev() {
        let idx = ((millis >> (i * 5)) & 0x1f) as usize;
        result.push(TID_ALPHABET[idx]);
    }

    // Clock: 2 characters (10 bits), big-endian
    for i in (0..2).rev() {
        let idx = ((clock as u32 >> (i * 5)) & 0x1f) as usize;
        result.push(TID_ALPHABET[idx]);
    }

    // Safety: all characters are from our alphabet
    unsafe { String::from_utf8_unchecked(result) }
}

/// Parse a TID into (timestamp_millis, clock).
pub fn parse_tid(tid: &str) -> Option<(u64, u16)> {
    if tid.len() != 13 {
        return None;
    }
    let mut millis: u64 = 0;
    for ch in tid[0..11].chars() {
        let val = tid_char_value(ch)? as u64;
        millis = (millis << 5) | val;
    }
    let mut clock: u16 = 0;
    for ch in tid[11..13].chars() {
        let val = tid_char_value(ch)? as u16;
        clock = (clock << 5) | val;
    }
    Some((millis, clock))
}

fn tid_char_value(ch: char) -> Option<u8> {
    TID_ALPHABET
        .iter()
        .position(|&b| b == ch as u8)
        .map(|p| p as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tid_length() {
        let tid = generate_tid();
        assert_eq!(tid.len(), 13, "TID should be 13 characters, got: {tid}");
    }

    #[test]
    fn test_tid_chars_valid() {
        let tid = generate_tid();
        for ch in tid.chars() {
            assert!(
                TID_ALPHABET.contains(&(ch as u8)),
                "invalid TID char: {ch}"
            );
        }
    }

    #[test]
    fn test_tid_unique() {
        let t1 = generate_tid();
        let t2 = generate_tid();
        assert_ne!(t1, t2);
    }

    #[test]
    fn test_tid_roundtrip() {
        let millis: u64 = 1_700_000_000_000; // some timestamp in ms
        let clock: u16 = 42;
        let tid = encode_tid(millis, clock);
        assert_eq!(tid.len(), 13);
        let (parsed_millis, parsed_clock) = parse_tid(&tid).unwrap();
        assert_eq!(parsed_millis, millis);
        assert_eq!(parsed_clock, clock);
    }

    #[test]
    fn test_tid_monotonic() {
        let t1 = generate_tid();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let t2 = generate_tid();
        let (m1, _) = parse_tid(&t1).unwrap();
        let (m2, _) = parse_tid(&t2).unwrap();
        assert!(m2 >= m1, "TIDs should be monotonically non-decreasing");
    }
}
