//! The messages a speaker takes for a room tuning, as bytes: the envelope, the tuning itself, and the answers. Pure: the bytes
//! are made and read here, and nothing is sent. The layout is the one wildheathen described in issue #271, and that their own tool
//! sent to their real speakers (protocol buffers: a field number and a type, then the value). Our commands were tried on one real set, with an Arc Ultra.
//!
//! An answer from a speaker is read strictly and with limits: a field that runs past the end, a number that never ends, a type
//! we don't know or too many fields is an error that says the answer could not be read. What the speaker sent is never shown.

use super::own_tuning::{Biquad, MAX_ID, MAX_MESSAGE, RATE};
use crate::i18n::msg;
use crate::R;

/// The envelope's version field.
const VERSION: &str = "v1alpha2";
/// The service that takes these calls.
const SERVICE: &str = "sonos.coreaudio.trueplay.v1.TrueplayService";
/// A message can name this many channels.
pub const MAX_CHANNELS: usize = 16;
/// An answer is read up to this many fields. The real ones have a few dozen.
const MAX_FIELDS: usize = 512;

/// The three calls we make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    GetDeviceConfig,
    Apply,
    Clear,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Method::GetDeviceConfig => "GetDeviceConfig",
            Method::Apply => "ApplySpectralTuning",
            Method::Clear => "ClearAllTunings",
        }
    }
}

fn varint(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while n > 127 {
        out.push((n & 127) as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

fn text_field(field: u32, bytes: &[u8]) -> Vec<u8> {
    let mut out = varint(u64::from(field) << 3 | 2);
    out.extend(varint(bytes.len() as u64));
    out.extend_from_slice(bytes);
    out
}

fn float_field(field: u32, x: f32) -> Vec<u8> {
    let mut out = varint(u64::from(field) << 3 | 5);
    out.extend(x.to_le_bytes());
    out
}

/// The envelope for a call. A call without a payload (`Clear`) has no payload field.
pub fn request(method: Method, payload: &[u8]) -> Vec<u8> {
    let mut out = text_field(1, VERSION.as_bytes());
    out.extend(text_field(2, SERVICE.as_bytes()));
    out.extend(text_field(3, method.name().as_bytes()));
    if !payload.is_empty() {
        out.extend(text_field(4, payload));
    }
    out
}

/// What `GetDeviceConfig` is asked: the speaker's own unit id.
pub fn config_payload(unit_id: &str) -> Vec<u8> {
    text_field(1, unit_id.as_bytes())
}

/// The tuning for one speaker: the ID, then each of its channels with a gain of 1 and exactly 16 biquads (the ones given, so
/// the caller fills the unused slots). Refused when the ID, the channel list or the size is over its limit.
pub fn apply_message(id: &str, channels: &[(u32, Vec<Biquad>)]) -> R<Vec<u8>> {
    if id.is_empty() || id.len() > MAX_ID || channels.len() > MAX_CHANNELS || channels.iter().any(|(_, b)| b.len() != super::own_tuning::MAX_FILTERS) {
        return Err(msg!("own-wire-shape").into());
    }
    let mut out = text_field(1, id.as_bytes());
    for (channel, biquads) in channels {
        let mut one = varint(8);
        one.extend(varint(u64::from(*channel)));
        one.extend(float_field(2, 1.0));
        for b in biquads {
            let mut numbers = Vec::new();
            for (i, x) in b.numbers().into_iter().enumerate() {
                numbers.extend(float_field(i as u32 + 1, x));
            }
            one.extend(text_field(3, &numbers));
        }
        out.extend(text_field(2, &one));
    }
    if out.len() > MAX_MESSAGE {
        return Err(msg!("own-wire-too-big", size = (out.len() as i64), max = (MAX_MESSAGE as i64)).into());
    }
    Ok(out)
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 with padding, as the speaker's JSON carries the bytes.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = u32::from(chunk[0]) << 16 | u32::from(*chunk.get(1).unwrap_or(&0)) << 8 | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Base64 read strictly: the standard alphabet, padding where it belongs, nothing else. `max` bytes at most.
pub fn base64_decode(text: &str, max: usize) -> R<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) || bytes.len() / 4 * 3 > max + 3 {
        return garbled();
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let quads = bytes.len() / 4;
    for (i, quad) in bytes.chunks(4).enumerate() {
        let pad = quad.iter().rev().take_while(|b| **b == b'=').count();
        if pad > 2 || (pad > 0 && i + 1 != quads) {
            return garbled();
        }
        let mut n = 0u32;
        for b in &quad[..4 - pad] {
            let Some(v) = ALPHABET.iter().position(|a| a == b) else { return garbled() };
            n = n << 6 | v as u32;
        }
        n <<= 6 * pad as u32;
        out.extend_from_slice(&n.to_be_bytes()[1..4 - pad]);
    }
    if out.len() > max {
        return garbled();
    }
    Ok(out)
}

/// One field of a message.
#[derive(Clone, Debug, PartialEq)]
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Float(f32),
    /// Eight bytes we have no use for.
    Wide,
}

fn garbled<T>() -> R<T> {
    Err(msg!("own-wire-garbled").into())
}

fn fields(bytes: &[u8]) -> R<Vec<(u32, Value<'_>)>> {
    let mut at = 0;
    let mut out = Vec::new();
    let next_varint = |at: &mut usize| -> Option<u64> {
        let (mut n, mut shift) = (0u64, 0u32);
        loop {
            let byte = *bytes.get(*at)?;
            *at += 1;
            n |= u64::from(byte & 127).checked_shl(shift)?;
            if byte < 128 {
                return Some(n);
            }
            shift += 7;
            if shift > 63 {
                return None;
            }
        }
    };
    while at < bytes.len() {
        if out.len() >= MAX_FIELDS {
            return garbled();
        }
        let Some(tag) = next_varint(&mut at) else { return garbled() };
        let field = u32::try_from(tag >> 3).ok().filter(|f| *f > 0);
        let Some(field) = field else { return garbled() };
        let value = match tag & 7 {
            0 => match next_varint(&mut at) {
                Some(n) => Value::Number(n),
                None => return garbled(),
            },
            2 => {
                let Some(len) = next_varint(&mut at).and_then(|l| usize::try_from(l).ok()) else { return garbled() };
                let Some(end) = at.checked_add(len).filter(|e| *e <= bytes.len()) else { return garbled() };
                let v = Value::Bytes(&bytes[at..end]);
                at = end;
                v
            }
            5 => {
                let Some(raw) = bytes.get(at..at + 4) else { return garbled() };
                at += 4;
                Value::Float(f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
            }
            1 => {
                if bytes.len() < at + 8 {
                    return garbled();
                }
                at += 8;
                Value::Wide
            }
            _ => return garbled(),
        };
        out.push((field, value));
    }
    Ok(out)
}

fn bytes_of<'a>(list: &[(u32, Value<'a>)], field: u32) -> Vec<&'a [u8]> {
    list.iter().filter_map(|(f, v)| match v {
        Value::Bytes(b) if *f == field => Some(*b),
        _ => None,
    }).collect()
}

fn number_of(list: &[(u32, Value<'_>)], field: u32) -> Option<u64> {
    list.iter().find_map(|(f, v)| match v {
        Value::Number(n) if *f == field => Some(*n),
        _ => None,
    })
}

/// The answer to a call: its payload, and the error text when the speaker gave one. A filled error is a failure even when
/// the HTTP answer was fine. The text is kept for a test only: nothing shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub payload: Vec<u8>,
    pub failed: bool,
}

pub fn read_answer(bytes: &[u8]) -> R<Answer> {
    let list = fields(bytes)?;
    let payload = bytes_of(&list, 2).first().map(|b| b.to_vec()).unwrap_or_default();
    let failed = bytes_of(&list, 3).iter().any(|e| !e.is_empty());
    Ok(Answer { payload, failed })
}

/// What `ApplySpectralTuning` answers: 1 is success. A payload with no status, or any other number, is not a success.
pub fn read_status(payload: &[u8]) -> R<u64> {
    Ok(number_of(&fields(payload)?, 1).unwrap_or(0))
}

/// One channel a speaker says it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelConfig {
    pub channel: u32,
    pub rate: u32,
}

/// What a speaker says about its channels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceConfig {
    pub channels: Vec<ChannelConfig>,
    /// How many biquads a channel takes.
    pub biquads: u32,
}

pub fn read_config(payload: &[u8]) -> R<DeviceConfig> {
    let list = fields(payload)?;
    let mut channels = Vec::new();
    for raw in bytes_of(&list, 1) {
        let one = fields(raw)?;
        let (Some(channel), Some(rate)) = (number_of(&one, 1), number_of(&one, 3)) else { return garbled() };
        let (Ok(channel), Ok(rate)) = (u32::try_from(channel), u32::try_from(rate)) else { return garbled() };
        channels.push(ChannelConfig { channel, rate });
    }
    let biquads = number_of(&list, 4).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
    Ok(DeviceConfig { channels, biquads })
}

/// Whether the rate a channel reports is the one our filters are worked out for.
pub fn rate_fits(rate: u32) -> bool {
    f64::from(rate) == RATE
}

/// A message read back, to check what was made (and for tests): the ID and, per channel, the gain and the biquads.
pub type Read = (String, Vec<(u32, f32, Vec<Biquad>)>);

pub fn read_apply_message(bytes: &[u8]) -> R<Read> {
    let list = fields(bytes)?;
    let Some(id) = bytes_of(&list, 1).first().and_then(|b| std::str::from_utf8(b).ok()) else { return garbled() };
    let mut channels = Vec::new();
    for raw in bytes_of(&list, 2) {
        let one = fields(raw)?;
        let Some(channel) = number_of(&one, 1).and_then(|n| u32::try_from(n).ok()) else { return garbled() };
        let gain = one.iter().find_map(|(f, v)| if let (2, Value::Float(x)) = (f, v) { Some(*x) } else { None }).unwrap_or(0.0);
        let mut quads = Vec::new();
        for q in bytes_of(&one, 3) {
            let n = fields(q)?;
            let x = |i: u32| n.iter().find_map(|(f, v)| if let (true, Value::Float(x)) = (*f == i, v) { Some(*x) } else { None });
            let (Some(b0), Some(b1), Some(b2), Some(a1), Some(a2)) = (x(1), x(2), x(3), x(4), x(5)) else { return garbled() };
            quads.push(Biquad { b0, b1, b2, a1, a2 });
        }
        channels.push((channel, gain, quads));
    }
    Ok((id.to_string(), channels))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::own_tuning::{biquads, Filter, Kind, NEUTRAL};

    const VECTORS: &str = include_str!("own_tuning_vectors.txt");

    /// A line of the vectors file, made by the reference script (build.py) and read here as bytes.
    fn vector(name: &str) -> Vec<u8> {
        let hex = VECTORS.lines().find_map(|l| l.strip_prefix(&format!("{name} "))).unwrap_or_else(|| panic!("no vector {name}"));
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect()
    }

    const ID: &str = "trueplay_000000000000_6.2.7.0_2027-01-01_00-00-00";

    fn cut() -> Vec<Biquad> {
        biquads(&[Filter { kind: Kind::Peak, hz: 400.0, db: -8.0, q: 1.4 }, Filter { kind: Kind::Peak, hz: 2500.0, db: -8.0, q: 1.4 }])
    }

    #[test]
    fn the_tuning_message_is_byte_for_byte_the_one_the_reference_script_makes() {
        let message = apply_message(ID, &[(1, cut()), (4, biquads(&[]))]).unwrap();
        assert_eq!(message, vector("message"));
        assert_eq!(message.len(), 935);
        assert_eq!(request(Method::Apply, &message), vector("apply"));
    }

    #[test]
    fn the_other_two_calls_are_byte_for_byte_the_reference_too() {
        assert_eq!(request(Method::Clear, &[]), vector("clear"));
        assert_eq!(request(Method::GetDeviceConfig, &config_payload("RINCON_000000000001400")), vector("get"));
    }

    #[test]
    fn a_message_reads_back_as_what_was_made() {
        let (id, channels) = read_apply_message(&vector("message")).unwrap();
        assert_eq!(id, ID);
        assert_eq!(channels.len(), 2);
        assert_eq!((channels[0].0, channels[0].1, channels[0].2.len()), (1, 1.0, 16));
        assert_eq!(channels[0].2, cut());
        assert_eq!(channels[1].2, vec![NEUTRAL; 16]);
    }

    #[test]
    fn answers_are_read_and_an_error_counts_even_with_a_payload() {
        let good = read_answer(&vector("ok")).unwrap();
        assert!(!good.failed);
        assert_eq!(read_status(&good.payload).unwrap(), 1);
        // an envelope with an error field filled
        let mut bad = vector("ok");
        bad.extend(text_field(3, b"something went wrong for RINCON_000000000001400"));
        assert!(read_answer(&bad).unwrap().failed);
        // an empty error field is no error
        let mut empty = vector("ok");
        empty.extend(text_field(3, b""));
        assert!(!read_answer(&empty).unwrap().failed);
        // a payload with no status is not a success
        assert_eq!(read_status(&[]).unwrap(), 0);
    }

    #[test]
    fn the_device_config_gives_channels_rates_and_biquads() {
        let answer = read_answer(&vector("cfg")).unwrap();
        let config = read_config(&answer.payload).unwrap();
        assert_eq!(config.channels.iter().map(|c| c.channel).collect::<Vec<_>>(), [1, 2, 3]);
        assert!(config.channels.iter().all(|c| rate_fits(c.rate)));
        assert_eq!(config.biquads, 16);
        assert!(!rate_fits(48000));
    }

    #[test]
    fn garbled_answers_are_errors_and_never_panics() {
        let whole = vector("cfg");
        // every cut of a real answer, and every single changed byte, ends in a value or an error, never a panic
        for n in 0..whole.len() {
            let _ = read_answer(&whole[..n]);
            let _ = read_config(&whole[..n]);
        }
        for i in 0..whole.len() {
            for b in [0u8, 0x7f, 0x80, 0xff, 0x0a, 0x0b] {
                let mut x = whole.clone();
                x[i] = b;
                let _ = read_answer(&x).and_then(|a| read_config(&a.payload));
            }
        }
        // a number that never ends, a length past the end, a type we don't know, field 0
        assert!(read_answer(&[0x08, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80]).is_err());
        assert!(read_answer(&[0x12, 0x05, 0x01]).is_err());
        assert!(read_answer(&[0x0b]).is_err());
        assert!(read_answer(&[0x00, 0x01]).is_err());
        assert!(read_answer(&[0x15, 0x00, 0x00]).is_err());
        let text = read_answer(&[0x12, 0x05, 0x01]).unwrap_err().to_string();
        assert!(!text.contains("0x"), "{text}");
        // too many fields
        let many: Vec<u8> = (0..MAX_FIELDS + 1).flat_map(|_| [0x08, 0x01]).collect();
        assert!(read_answer(&many).is_err());
        // a channel without its number
        let one = text_field(1, &[0x18, 0x01]);
        assert!(read_config(&one).is_err());
    }

    #[test]
    fn base64_is_the_standard_one_and_strict() {
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64_encode(plain.as_bytes()), coded);
            assert_eq!(base64_decode(coded, 100).unwrap(), plain.as_bytes());
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(base64_decode(&base64_encode(&all), 256).unwrap(), all);
        // padding in the middle, a wrong length, a letter that is not in the alphabet, too long
        for bad in ["Zg==Zm9v", "Zg=", "Zm9", "Zm9v!", "Zm 9v", "Z===", "Zm9vYmFy"] {
            let limit = if bad == "Zm9vYmFy" { 3 } else { 100 };
            assert!(base64_decode(bad, limit).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_message_over_its_limits_is_refused() {
        assert!(apply_message("", &[(1, biquads(&[]))]).is_err());
        assert!(apply_message(&"x".repeat(129), &[(1, biquads(&[]))]).is_err());
        assert!(apply_message(ID, &[(1, vec![NEUTRAL; 15])]).is_err(), "a channel takes exactly 16");
        assert!(apply_message(ID, &vec![(1, biquads(&[])); 17]).is_err());
        assert!(apply_message(ID, &vec![(1, biquads(&[])); 16]).is_ok());
        assert!(apply_message(&"x".repeat(128), &[(1, biquads(&[]))]).is_ok());
    }
}
