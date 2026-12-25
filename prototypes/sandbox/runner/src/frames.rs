//! Splits what a container sends into frames, without trusting any of it.

use bytes::{Buf, Bytes, BytesMut};
use sandbox_protocol::{FrameKind, MAX_FRAME};

const START: usize = 5;

#[derive(Default)]
pub struct FrameReader {
    buffer: BytesMut,
}

impl FrameReader {
    pub fn add(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole frame, if there is one.
    pub fn next(&mut self) -> Result<Option<(FrameKind, Bytes)>, &'static str> {
        let Some(start) = self.buffer.first_chunk::<START>() else {
            return Ok(None);
        };
        let kind = FrameKind::from_byte(start[0]).ok_or("unknown kind of frame")?;
        let length = u32::from_le_bytes([start[1], start[2], start[3], start[4]]) as usize;
        if length > MAX_FRAME {
            return Err("frame too long");
        }
        if self.buffer.len() < START + length {
            return Ok(None);
        }
        self.buffer.advance(START);
        Ok(Some((kind, self.buffer.split_to(length).freeze())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(kind: u8, length: u32, content: &[u8]) -> Vec<u8> {
        [&[kind][..], &length.to_le_bytes(), content].concat()
    }

    #[test]
    fn frames_arrive_whole_however_they_are_cut() {
        let bytes = [frame(1, 3, b"abc"), frame(2, 0, b"")].concat();
        for cut in 0..bytes.len() {
            let mut reader = FrameReader::default();
            let mut seen = Vec::new();
            for part in [&bytes[..cut], &bytes[cut..]] {
                reader.add(part);
                while let Some((kind, content)) = reader.next().unwrap() {
                    seen.push((kind, content.to_vec()));
                }
            }
            let expected = [
                (FrameKind::Stdout, b"abc".to_vec()),
                (FrameKind::Stderr, vec![]),
            ];
            assert_eq!(seen, expected, "cut at {cut}");
        }
    }

    #[test]
    fn unknown_kinds_are_refused() {
        let mut reader = FrameReader::default();
        reader.add(&frame(9, 0, b""));
        assert!(reader.next().is_err());
    }

    #[test]
    fn a_huge_length_is_refused_before_waiting_for_the_content() {
        let mut reader = FrameReader::default();
        reader.add(&frame(1, u32::MAX, b""));
        assert!(reader.next().is_err());
    }
}
