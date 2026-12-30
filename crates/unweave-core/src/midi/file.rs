//! A standard MIDI file with one track. Adapted from Prisjam's `analyze/notes.rs`
//! (MIT OR Apache-2.0), commit 997636c. Changed: it names its track.

use super::Note;

/// Steps in a beat.
const STEPS: u16 = 480;

/// `program` is a General MIDI instrument, or nothing for drums, which have their own channel.
pub fn encode(name: &str, notes: &[Note], bpm: Option<f64>, program: Option<u8>) -> Vec<u8> {
    let bpm = bpm.unwrap_or(120.0);
    let channel = if program.is_some() { 0 } else { 9 };
    let step = |seconds: f64| (seconds.max(0.0) * f64::from(STEPS) * bpm / 60.0).round() as u32;
    // When, whether it starts, and the message. Ends come before starts at the same moment.
    let mut events: Vec<(u32, bool, [u8; 3])> = Vec::with_capacity(notes.len() * 2);
    for note in notes {
        let strength = (note.strength * 127.0).round().clamp(1.0, 127.0) as u8;
        let start = step(note.start);
        events.push((start, true, [0x90 | channel, note.pitch & 0x7F, strength]));
        events.push((step(note.end).max(start + 1), false, [0x80 | channel, note.pitch & 0x7F, 0]));
    }
    events.sort();

    let mut track = vec![0, 0xFF, 0x03];
    length(&mut track, name.len() as u32);
    track.extend(name.bytes());
    track.extend([0, 0xFF, 0x51, 3]);
    track.extend(&((60_000_000.0 / bpm).round() as u32).to_be_bytes()[1..]);
    if let Some(program) = program {
        track.extend([0, 0xC0 | channel, program & 0x7F]);
    }
    let mut now = 0;
    for (at, _, message) in events {
        length(&mut track, at - now);
        track.extend(message);
        now = at;
    }
    track.extend([0, 0xFF, 0x2F, 0]);

    let mut out = Vec::with_capacity(track.len() + 22);
    out.extend(b"MThd\0\0\0\x06\0\0\0\x01");
    out.extend(STEPS.to_be_bytes());
    out.extend(b"MTrk");
    out.extend((track.len() as u32).to_be_bytes());
    out.extend(track);
    out
}

/// A number as MIDI writes it: seven bits a byte, and the last byte without its top bit.
fn length(out: &mut Vec<u8>, value: u32) {
    for shift in [28, 21, 14, 7] {
        if value >> shift > 0 {
            out.push((value >> shift) as u8 & 0x7F | 0x80);
        }
    }
    out.push(value as u8 & 0x7F);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_exactly_as_the_standard_says() {
        let notes = [
            Note { start: 0.5, end: 1.0, pitch: 60, strength: 0.5 },
            Note { start: 1.0, end: 2.0, pitch: 60, strength: 1.0 },
        ];
        let file = encode("Bass", &notes, Some(120.0), Some(33));
        let mut expected = b"MThd\0\0\0\x06\0\0\0\x01\x01\xE0MTrk\0\0\0\x29".to_vec();
        expected.extend(b"\0\xFF\x03\x04Bass\0\xFF\x51\x03\x07\xA1\x20\0\xC0\x21");
        expected.extend(b"\x83\x60\x90\x3C\x40\x83\x60\x80\x3C\0\0\x90\x3C\x7F\x87\x40\x80\x3C\0\0\xFF\x2F\0");
        assert_eq!(file, expected);
    }

    #[test]
    fn long_waits_are_written_in_full() {
        for (value, bytes) in [(0, &[0u8][..]), (127, &[0x7F]), (128, &[0x81, 0]), (0x0FFF_FFFF, &[255, 255, 255, 127])]
        {
            let mut out = Vec::new();
            length(&mut out, value);
            assert_eq!(out, bytes);
        }
    }
}
