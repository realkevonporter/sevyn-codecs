//! Round 2: streaming/container layer — incremental demuxing, seek
//! indexes, Opus packet inspection, and adaptive-bitrate ladder/manifest
//! generation for cutscene streaming.
//!
//! Round 1 parsed whole files. Streaming playback (and network delivery)
//! needs the opposite shape: feed arbitrary byte chunks, get complete
//! packets out, never require the whole file. Both demuxers here are
//! push-based state machines with bounded buffering (one incomplete
//! page/frame), verified by feeding them one byte at a time in tests.

use crate::{parse_ogg_pages, OggPage};

// ------------------------------------------------------------ Ogg writer
fn ogg_crc(data: &[u8]) -> u32 {
    let mut crc: u32 = 0;
    for &byte in data {
        crc ^= (byte as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04c1_1db7
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Serialize one Ogg page (payload <= 255*255 bytes, single packet segment
/// run). Round-trips through round-1 `parse_ogg_pages` including CRC.
pub fn write_ogg_page(
    serial: u32,
    sequence: u32,
    granule_position: u64,
    header_type: u8,
    payload: &[u8],
) -> Result<Vec<u8>, String> {
    if payload.len() > 255 * 255 {
        return Err("ogg: payload too large for one page".into());
    }
    let mut segments = Vec::new();
    let mut remaining = payload.len();
    loop {
        let take = remaining.min(255);
        segments.push(take as u8);
        remaining -= take;
        if take < 255 {
            break;
        }
    }
    let mut page = Vec::with_capacity(27 + segments.len() + payload.len());
    page.extend_from_slice(b"OggS");
    page.push(0); // version
    page.push(header_type);
    page.extend_from_slice(&granule_position.to_le_bytes());
    page.extend_from_slice(&serial.to_le_bytes());
    page.extend_from_slice(&sequence.to_le_bytes());
    page.extend_from_slice(&[0, 0, 0, 0]); // CRC placeholder
    page.push(segments.len() as u8);
    page.extend_from_slice(&segments);
    page.extend_from_slice(payload);
    let crc = ogg_crc(&page);
    page[22..26].copy_from_slice(&crc.to_le_bytes());
    Ok(page)
}

// ------------------------------------------------------------ incremental demux
/// Push-based Ogg demuxer: feed chunks, receive complete pages.
#[derive(Default)]
pub struct OggDemuxer {
    buffer: Vec<u8>,
    pub pages_emitted: usize,
    pub bytes_fed: usize,
}

impl OggDemuxer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn buffered_bytes(&self) -> usize {
        self.buffer.len()
    }
    pub fn feed(&mut self, chunk: &[u8]) -> Result<Vec<OggPage>, String> {
        self.bytes_fed += chunk.len();
        self.buffer.extend_from_slice(chunk);
        let mut out = Vec::new();
        loop {
            if self.buffer.len() < 27 {
                break;
            }
            if &self.buffer[0..4] != b"OggS" {
                return Err("ogg demux: lost sync (bad capture pattern)".into());
            }
            let segment_count = self.buffer[26] as usize;
            if self.buffer.len() < 27 + segment_count {
                break;
            }
            let payload_len: usize = self.buffer[27..27 + segment_count]
                .iter()
                .map(|&s| s as usize)
                .sum();
            let page_len = 27 + segment_count + payload_len;
            if self.buffer.len() < page_len {
                break;
            }
            let page_bytes: Vec<u8> = self.buffer.drain(..page_len).collect();
            let mut pages = parse_ogg_pages(&page_bytes)?;
            out.append(&mut pages);
            self.pages_emitted += 1;
        }
        Ok(out)
    }
    /// End of stream: anything buffered is a truncated page.
    pub fn finish(&self) -> Result<(), String> {
        if self.buffer.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "ogg demux: {} truncated bytes at end of stream",
                self.buffer.len()
            ))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IvfFrame {
    pub timestamp: u64,
    pub data: Vec<u8>,
}

/// Push-based IVF demuxer (32-byte header, then size+timestamp frames).
#[derive(Default)]
pub struct IvfDemuxer {
    buffer: Vec<u8>,
    header_consumed: bool,
    pub frames_emitted: usize,
}

impl IvfDemuxer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn feed(&mut self, chunk: &[u8]) -> Result<Vec<IvfFrame>, String> {
        self.buffer.extend_from_slice(chunk);
        if !self.header_consumed {
            if self.buffer.len() < 32 {
                return Ok(Vec::new());
            }
            if &self.buffer[0..4] != b"DKIF" {
                return Err("ivf demux: bad DKIF signature".into());
            }
            self.buffer.drain(..32);
            self.header_consumed = true;
        }
        let mut out = Vec::new();
        loop {
            if self.buffer.len() < 12 {
                break;
            }
            let size = u32::from_le_bytes(self.buffer[0..4].try_into().unwrap()) as usize;
            if size > 64 * 1024 * 1024 {
                return Err(format!("ivf demux: implausible frame size {size}"));
            }
            if self.buffer.len() < 12 + size {
                break;
            }
            let timestamp = u64::from_le_bytes(self.buffer[4..12].try_into().unwrap());
            let data = self.buffer[12..12 + size].to_vec();
            self.buffer.drain(..12 + size);
            self.frames_emitted += 1;
            out.push(IvfFrame { timestamp, data });
        }
        Ok(out)
    }
    pub fn finish(&self) -> Result<(), String> {
        if self.buffer.is_empty() && self.header_consumed {
            Ok(())
        } else {
            Err("ivf demux: truncated stream".into())
        }
    }
}

/// Serialize an IVF stream (header + frames); used for cutscene packaging
/// and as the demuxer test fixture.
pub fn write_ivf(width: u16, height: u16, frame_rate: u32, frames: &[IvfFrame]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"DKIF");
    out.extend_from_slice(&0u16.to_le_bytes()); // version
    out.extend_from_slice(&32u16.to_le_bytes()); // header length
    out.extend_from_slice(b"AV01");
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&frame_rate.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // time scale
    out.extend_from_slice(&(frames.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // unused
    for frame in frames {
        out.extend_from_slice(&(frame.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&frame.timestamp.to_le_bytes());
        out.extend_from_slice(&frame.data);
    }
    out
}

/// Seek index over an IVF byte stream: (timestamp, byte offset, size) per
/// frame, built in one pass; seek = binary search for nearest frame at or
/// before a timestamp.
#[derive(Clone, Debug, Default)]
pub struct IvfIndex {
    pub entries: Vec<(u64, usize, usize)>,
}

impl IvfIndex {
    pub fn build(data: &[u8]) -> Result<Self, String> {
        if data.len() < 32 || &data[0..4] != b"DKIF" {
            return Err("ivf index: bad header".into());
        }
        let mut entries = Vec::new();
        let mut pos = 32usize;
        while pos + 12 <= data.len() {
            let size = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            let timestamp = u64::from_le_bytes(data[pos + 4..pos + 12].try_into().unwrap());
            if pos + 12 + size > data.len() {
                return Err("ivf index: truncated frame".into());
            }
            entries.push((timestamp, pos, size));
            pos += 12 + size;
        }
        Ok(IvfIndex { entries })
    }
    pub fn seek(&self, timestamp: u64) -> Option<(u64, usize, usize)> {
        let idx = self.entries.partition_point(|e| e.0 <= timestamp);
        if idx == 0 {
            self.entries.first().copied()
        } else {
            Some(self.entries[idx - 1])
        }
    }
    pub fn duration_frames(&self) -> u64 {
        self.entries.last().map(|e| e.0 + 1).unwrap_or(0)
    }
}

// ------------------------------------------------------------ Opus packets
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OpusMode {
    Silk,
    Hybrid,
    Celt,
}

#[derive(Clone, Copy, Debug)]
pub struct OpusToc {
    pub mode: OpusMode,
    pub bandwidth_khz: u32,
    pub stereo: bool,
    pub frame_duration_ms: f32,
    pub frame_count_code: u8,
}

/// Parse the Opus TOC byte (RFC 6716 §3.1): config selects mode/bandwidth/
/// frame duration. This is what a streaming layer needs to schedule audio
/// without decoding it.
pub fn parse_opus_toc(packet: &[u8]) -> Result<OpusToc, String> {
    let toc = *packet.first().ok_or("opus: empty packet")?;
    let config = toc >> 3;
    let stereo = toc & 0x04 != 0;
    let frame_count_code = toc & 0x03;
    // (mode, bandwidth kHz, frame ms) per config 0..31.
    let (mode, bandwidth_khz, frame_duration_ms) = match config {
        0..=3 => (OpusMode::Silk, 8, [10.0, 20.0, 40.0, 60.0][config as usize]),
        4..=7 => (
            OpusMode::Silk,
            12,
            [10.0, 20.0, 40.0, 60.0][(config - 4) as usize],
        ),
        8..=11 => (
            OpusMode::Silk,
            16,
            [10.0, 20.0, 40.0, 60.0][(config - 8) as usize],
        ),
        12..=13 => (OpusMode::Hybrid, 24, [10.0, 20.0][(config - 12) as usize]),
        14..=15 => (OpusMode::Hybrid, 48, [10.0, 20.0][(config - 14) as usize]),
        16..=19 => (
            OpusMode::Celt,
            8,
            [2.5, 5.0, 10.0, 20.0][(config - 16) as usize],
        ),
        20..=23 => (
            OpusMode::Celt,
            16,
            [2.5, 5.0, 10.0, 20.0][(config - 20) as usize],
        ),
        24..=27 => (
            OpusMode::Celt,
            24,
            [2.5, 5.0, 10.0, 20.0][(config - 24) as usize],
        ),
        _ => (
            OpusMode::Celt,
            48,
            [2.5, 5.0, 10.0, 20.0][(config - 28) as usize],
        ),
    };
    Ok(OpusToc {
        mode,
        bandwidth_khz,
        stereo,
        frame_duration_ms,
        frame_count_code,
    })
}

// ------------------------------------------------------------ ABR ladder
#[derive(Clone, Debug, PartialEq)]
pub struct LadderRung {
    pub width: u32,
    pub height: u32,
    pub video_kbps: u32,
    pub audio_kbps: u32,
}

/// Adaptive ladder for a source resolution: rungs at 100/66/50/33% scale
/// with bitrate from a bits-per-pixel model (AV1 ~0.08 bpp at 30fps for
/// cutscene content), floored so low rungs stay watchable.
pub fn abr_ladder(source_w: u32, source_h: u32, fps: u32) -> Vec<LadderRung> {
    let mut rungs = Vec::new();
    for &(scale_num, scale_den) in &[(1u32, 1u32), (2, 3), (1, 2), (1, 3)] {
        let w = (source_w * scale_num / scale_den).max(160) & !1;
        let h = (source_h * scale_num / scale_den).max(90) & !1;
        if rungs.last().is_some_and(|r: &LadderRung| r.width == w) {
            continue;
        }
        let kbps = ((w as f64 * h as f64 * fps as f64 * 0.08) / 1000.0).round() as u32;
        rungs.push(LadderRung {
            width: w,
            height: h,
            video_kbps: kbps.max(200),
            audio_kbps: if scale_num == scale_den { 128 } else { 64 },
        });
    }
    rungs
}

/// Pick the highest rung a measured throughput sustains with 25% headroom.
pub fn pick_rung(ladder: &[LadderRung], throughput_kbps: u32) -> Option<usize> {
    let budget = throughput_kbps as f64 * 0.75;
    ladder
        .iter()
        .position(|r| (r.video_kbps + r.audio_kbps) as f64 <= budget)
        .or(if ladder.is_empty() {
            None
        } else {
            Some(ladder.len() - 1)
        })
}

/// HLS-style master manifest text for the ladder (segment files are
/// `<name>_<height>p_<segment>.ivf` / `.opus` in our container layout).
pub fn master_manifest(
    name: &str,
    ladder: &[LadderRung],
    segment_seconds: u32,
    segments: u32,
) -> String {
    let mut s = String::from("#EXTM3U\n#EXT-X-VERSION:6\n");
    for rung in ladder {
        s.push_str(&format!(
            "#EXT-X-STREAM-INF:BANDWIDTH={},RESOLUTION={}x{},CODECS=\"av01.0.08M.08,opus\"\n{}_{}p.m3u8\n",
            (rung.video_kbps + rung.audio_kbps) * 1000,
            rung.width,
            rung.height,
            name,
            rung.height
        ));
    }
    s.push_str(&format!("#EXT-X-TARGETDURATION:{segment_seconds}\n"));
    for i in 0..segments {
        s.push_str(&format!(
            "#EXTINF:{segment_seconds}.0,\n{name}_seg{i:04}.ivf\n"
        ));
    }
    s.push_str("#EXT-X-ENDLIST\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogg_writer_roundtrips_and_demuxes_byte_by_byte() {
        let mut stream = Vec::new();
        for seq in 0..5u32 {
            let payload = vec![seq as u8; 100 + seq as usize * 60]; // crosses 255 segment
            stream.extend(
                write_ogg_page(
                    42,
                    seq,
                    seq as u64 * 960,
                    if seq == 0 { 2 } else { 0 },
                    &payload,
                )
                .unwrap(),
            );
        }
        let whole = parse_ogg_pages(&stream).unwrap();
        assert_eq!(whole.len(), 5);
        let mut demux = OggDemuxer::new();
        let mut pages = Vec::new();
        for byte in &stream {
            pages.extend(demux.feed(&[*byte]).unwrap());
            assert!(demux.buffered_bytes() < 600, "buffer must stay bounded");
        }
        demux.finish().unwrap();
        assert_eq!(pages, whole);
        // Truncation is an error, not silent loss.
        let mut demux2 = OggDemuxer::new();
        demux2.feed(&stream[..stream.len() - 3]).unwrap();
        assert!(demux2.finish().is_err());
    }

    #[test]
    fn ivf_demux_index_and_seek() {
        let frames: Vec<IvfFrame> = (0..30u64)
            .map(|i| IvfFrame {
                timestamp: i,
                data: vec![i as u8; 50 + i as usize],
            })
            .collect();
        let stream = write_ivf(1920, 1080, 30, &frames);
        let mut demux = IvfDemuxer::new();
        let mut out = Vec::new();
        for chunk in stream.chunks(7) {
            out.extend(demux.feed(chunk).unwrap());
        }
        demux.finish().unwrap();
        assert_eq!(out, frames);
        let index = IvfIndex::build(&stream).unwrap();
        assert_eq!(index.entries.len(), 30);
        assert_eq!(index.duration_frames(), 30);
        let (ts, offset, _) = index.seek(17).unwrap();
        assert_eq!(ts, 17);
        assert_eq!(&stream[offset + 12], &17u8);
        assert_eq!(index.seek(10_000).unwrap().0, 29);
    }

    #[test]
    fn opus_toc_parsing() {
        // Config 31 (CELT fullband 20ms), stereo, code 0: toc = 31<<3|4 = 252.
        let toc = parse_opus_toc(&[252, 0, 0]).unwrap();
        assert_eq!(toc.mode, OpusMode::Celt);
        assert_eq!(toc.bandwidth_khz, 48);
        assert_eq!(toc.frame_duration_ms, 20.0);
        assert!(toc.stereo);
        // Config 1 (SILK narrowband 20ms) mono: toc = 8.
        let toc = parse_opus_toc(&[8]).unwrap();
        assert_eq!(toc.mode, OpusMode::Silk);
        assert_eq!(toc.bandwidth_khz, 8);
        assert!(!toc.stereo);
        assert!(parse_opus_toc(&[]).is_err());
    }

    #[test]
    fn abr_ladder_and_manifest() {
        let ladder = abr_ladder(1920, 1080, 30);
        eprintln!("ladder: {ladder:?}");
        assert_eq!(ladder.len(), 4);
        assert_eq!((ladder[0].width, ladder[0].height), (1920, 1080));
        // 1920*1080*30*0.08/1000 = 4977 kbps.
        assert!((ladder[0].video_kbps as i32 - 4977).abs() < 5);
        assert!(ladder.windows(2).all(|w| w[0].video_kbps > w[1].video_kbps));
        assert_eq!(pick_rung(&ladder, 20_000), Some(0));
        assert_eq!(pick_rung(&ladder, 1_000), Some(3));
        let manifest = master_manifest("intro", &ladder, 4, 3);
        assert!(manifest.contains("av01"));
        assert!(manifest.contains("intro_seg0002.ivf"));
        assert!(manifest.contains("intro_1080p.m3u8"));
        assert!(manifest.ends_with("#EXT-X-ENDLIST\n"));
    }
}
