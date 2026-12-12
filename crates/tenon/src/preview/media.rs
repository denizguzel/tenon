//! Audio and video files described from their headers: duration, picture size, frame
//! rate and codecs. Reads MP4/MOV, Matroska/WebM, WAV, MP3, FLAC and Ogg by hand; no
//! decoding.

/// The container a media file is in, by its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Container {
    /// MP4, MOV, M4A and the other ISO base media files.
    Mp4,
    Matroska,
    Wav,
    Mp3,
    Flac,
    Ogg,
}

impl Container {
    /// The name people know the format by (not translated: these are names).
    pub(crate) fn name(self, info: &MediaInfo) -> &'static str {
        match self {
            Container::Mp4 => info.brand.unwrap_or("MP4"),
            Container::Matroska if info.webm => "WebM",
            Container::Matroska => "Matroska",
            Container::Wav => "WAV",
            Container::Mp3 => "MP3",
            Container::Flac => "FLAC",
            Container::Ogg => "Ogg",
        }
    }
}

/// What `bytes` are, if they are a media file this module reads.
pub(crate) fn container(bytes: &[u8]) -> Option<Container> {
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    if bytes.get(4..8) == Some(b"ftyp") {
        // HEIF and AVIF pictures use the same boxes; they are no media files.
        let brand = bytes.get(8..12)?;
        let pictures: [&[u8]; 6] = [b"heic", b"heix", b"mif1", b"msf1", b"avif", b"avis"];
        (!pictures.contains(&brand)).then_some(Container::Mp4)
    } else if starts(&[0x1a, 0x45, 0xdf, 0xa3]) {
        Some(Container::Matroska)
    } else if starts(b"RIFF") && bytes.get(8..12) == Some(b"WAVE") {
        Some(Container::Wav)
    } else if starts(b"fLaC") {
        Some(Container::Flac)
    } else if starts(b"OggS") {
        Some(Container::Ogg)
    } else if starts(b"ID3")
        // Without a tag, two frames in a row: one sync word could be chance.
        || mp3_frame(bytes, 0).is_some_and(|frame| mp3_frame(bytes, frame.length).is_some())
    {
        Some(Container::Mp3)
    } else {
        None
    }
}

/// What a media file says about itself. Every field is optional: headers leave things
/// out, and damaged files are read as far as they go.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct MediaInfo {
    /// Seconds.
    pub(crate) duration: Option<f64>,
    pub(crate) video: Option<Video>,
    pub(crate) audio: Option<Audio>,
    /// `MOV` or `M4A` when an MP4 says it is one.
    pub(crate) brand: Option<&'static str>,
    /// A Matroska file whose doctype is `webm`.
    pub(crate) webm: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Video {
    pub(crate) codec: Option<String>,
    pub(crate) width: Option<u32>,
    pub(crate) height: Option<u32>,
    /// Frames per second.
    pub(crate) frame_rate: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Audio {
    pub(crate) codec: Option<String>,
    /// Hertz.
    pub(crate) sample_rate: Option<u32>,
    pub(crate) channels: Option<u16>,
    /// Bits per sample, for uncompressed and lossless audio.
    pub(crate) bits: Option<u16>,
}

/// Reads the headers of a media file in `container`.
pub(crate) fn info(container: Container, bytes: &[u8]) -> MediaInfo {
    match container {
        Container::Mp4 => mp4(bytes),
        Container::Matroska => matroska(bytes),
        Container::Wav => wav(bytes),
        Container::Mp3 => mp3(bytes),
        Container::Flac => flac(bytes),
        Container::Ogg => ogg(bytes),
    }
}

fn u16_be(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_be(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

fn u16_le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u64_le(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at + 8)?.try_into().ok()?))
}

fn seconds(units: u64, per_second: u64) -> Option<f64> {
    (per_second > 0).then(|| units as f64 / per_second as f64)
}

// ---- MP4 ----

/// The boxes directly inside `bytes`: `(type, body)`.
fn boxes(bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let size = u32_be(bytes, at)? as usize;
        let kind = bytes.get(at + 4..at + 8)?;
        let (header, size) = match size {
            0 => (8, bytes.len() - at),
            1 => (16, usize::try_from(u64_be(bytes, at + 8)?).ok()?),
            size => (8, size),
        };
        if size < header {
            return None;
        }
        // A box cut off at the end of the file is read as far as it goes.
        let body = bytes.get(at + header..(at + size).min(bytes.len()))?;
        at += size;
        Some((kind, body))
    })
}

fn child<'a>(bytes: &'a [u8], kind: &[u8]) -> Option<&'a [u8]> {
    boxes(bytes)
        .find(|(found, _)| *found == kind)
        .map(|(_, body)| body)
}

/// The time scale and duration of an `mvhd` or `mdhd` box.
fn mp4_duration(body: &[u8]) -> Option<(u64, u64)> {
    if body.first()? == &1 {
        Some((u32_be(body, 20)?.into(), u64_be(body, 24)?))
    } else {
        Some((u32_be(body, 12)?.into(), u32_be(body, 16)?.into()))
    }
}

fn mp4(bytes: &[u8]) -> MediaInfo {
    let mut info = MediaInfo {
        brand: match bytes.get(8..12) {
            Some(b"qt  ") => Some("MOV"),
            Some(b"M4A ") => Some("M4A"),
            _ => None,
        },
        ..MediaInfo::default()
    };
    let Some(moov) = child(bytes, b"moov") else {
        return info;
    };
    info.duration = child(moov, b"mvhd")
        .and_then(mp4_duration)
        .and_then(|(scale, duration)| seconds(duration, scale));
    for (kind, trak) in boxes(moov) {
        if kind != b"trak" {
            continue;
        }
        let Some(mdia) = child(trak, b"mdia") else {
            continue;
        };
        let handler = child(mdia, b"hdlr").and_then(|hdlr| hdlr.get(8..12));
        let stbl = child(mdia, b"minf").and_then(|minf| child(minf, b"stbl"));
        // The first sample description: its type is the codec.
        let entry = stbl
            .and_then(|stbl| child(stbl, b"stsd"))
            .and_then(|stsd| stsd.get(8..))
            .and_then(|entries| boxes(entries).next());
        let codec = entry.map(|(kind, _)| mp4_codec(kind));
        match handler {
            Some(b"vide") if info.video.is_none() => {
                let body = entry.map(|(_, body)| body).unwrap_or_default();
                let frames: Option<u64> = stbl.and_then(|stbl| child(stbl, b"stts")).map(|stts| {
                    let count = u32_be(stts, 4).unwrap_or(0) as usize;
                    (0..count)
                        .map_while(|i| u32_be(stts, 8 + i * 8))
                        .map(u64::from)
                        .sum()
                });
                let track_seconds = child(mdia, b"mdhd")
                    .and_then(mp4_duration)
                    .and_then(|(scale, duration)| seconds(duration, scale));
                info.video = Some(Video {
                    codec,
                    width: u16_be(body, 24).map(u32::from).filter(|w| *w > 0),
                    height: u16_be(body, 26).map(u32::from).filter(|h| *h > 0),
                    frame_rate: match (frames, track_seconds) {
                        (Some(frames), Some(seconds)) if frames > 0 && seconds > 0.0 => {
                            Some(frames as f64 / seconds)
                        }
                        _ => None,
                    },
                });
            }
            Some(b"soun") if info.audio.is_none() => {
                let body = entry.map(|(_, body)| body).unwrap_or_default();
                info.audio = Some(Audio {
                    codec,
                    channels: u16_be(body, 16).filter(|c| *c > 0),
                    sample_rate: u32_be(body, 24).map(|rate| rate >> 16).filter(|r| *r > 0),
                    bits: None,
                });
            }
            _ => {}
        }
    }
    info
}

fn mp4_codec(kind: &[u8]) -> String {
    let name = match kind {
        b"avc1" | b"avc3" => "H.264",
        b"hvc1" | b"hev1" => "H.265",
        b"av01" => "AV1",
        b"vp09" => "VP9",
        b"vp08" => "VP8",
        b"mp4v" => "MPEG-4 Visual",
        b"apcn" | b"apch" | b"apcs" | b"apco" | b"ap4h" => "ProRes",
        b"mp4a" => "AAC",
        b"Opus" => "Opus",
        b"fLaC" => "FLAC",
        b"alac" => "ALAC",
        b"ac-3" => "AC-3",
        b"ec-3" => "E-AC-3",
        b".mp3" => "MP3",
        b"lpcm" | b"sowt" | b"twos" | b"in24" | b"in32" | b"fl32" => "PCM",
        other => return String::from_utf8_lossy(other).trim().to_owned(),
    };
    name.to_owned()
}

// ---- Matroska ----

/// A variable-length integer at `at`: `(value, length)`. The id form keeps the marker
/// bit; sizes drop it. `None` for a size means "unknown" (all ones).
fn vint(bytes: &[u8], at: usize, keep_marker: bool) -> Option<(Option<u64>, usize)> {
    let first = *bytes.get(at)?;
    let length = first.leading_zeros() as usize + 1;
    if length > 8 {
        return None;
    }
    let mut value = if keep_marker {
        u64::from(first)
    } else {
        u64::from(first) & (0xff >> length)
    };
    for i in 1..length {
        value = (value << 8) | u64::from(*bytes.get(at + i)?);
    }
    let all_ones = (1u64 << (7 * length)) - 1;
    Some(((keep_marker || value != all_ones).then_some(value), length))
}

/// The elements directly inside `bytes`: `(id, body)`. An element of unknown size runs
/// to the end.
fn elements(bytes: &[u8]) -> impl Iterator<Item = (u64, &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (id, id_length) = vint(bytes, at, true)?;
        let (size, size_length) = vint(bytes, at + id_length, false)?;
        let start = at + id_length + size_length;
        let end = match size {
            Some(size) => start
                .saturating_add(usize::try_from(size).ok()?)
                .min(bytes.len()),
            None => bytes.len(),
        };
        let body = bytes.get(start..end)?;
        at = end;
        Some((id?, body))
    })
}

fn element_uint(body: &[u8]) -> Option<u64> {
    (body.len() <= 8).then(|| body.iter().fold(0, |value, b| (value << 8) | u64::from(*b)))
}

fn element_float(body: &[u8]) -> Option<f64> {
    match body.len() {
        4 => Some(f64::from(f32::from_be_bytes(body.try_into().ok()?))),
        8 => Some(f64::from_be_bytes(body.try_into().ok()?)),
        _ => None,
    }
}

const EBML_DOCTYPE: u64 = 0x4282;
const SEGMENT: u64 = 0x1853_8067;
const INFO: u64 = 0x1549_a966;
const TIMESTAMP_SCALE: u64 = 0x2a_d7b1;
const DURATION: u64 = 0x4489;
const TRACKS: u64 = 0x1654_ae6b;
const TRACK_ENTRY: u64 = 0xae;
const TRACK_TYPE: u64 = 0x83;
const CODEC_ID: u64 = 0x86;
const DEFAULT_DURATION: u64 = 0x23_e383;
const VIDEO: u64 = 0xe0;
const PIXEL_WIDTH: u64 = 0xb0;
const PIXEL_HEIGHT: u64 = 0xba;
const AUDIO: u64 = 0xe1;
const SAMPLING_FREQUENCY: u64 = 0xb5;
const CHANNELS: u64 = 0x9f;
const BIT_DEPTH: u64 = 0x6264;
const CLUSTER: u64 = 0x1f43_b675;

fn matroska(bytes: &[u8]) -> MediaInfo {
    let mut info = MediaInfo::default();
    for (id, body) in elements(bytes) {
        if id == 0x1a45_dfa3 {
            info.webm = elements(body)
                .find(|(id, _)| *id == EBML_DOCTYPE)
                .is_some_and(|(_, doctype)| doctype.starts_with(b"webm"));
        } else if id == SEGMENT {
            matroska_segment(body, &mut info);
            break;
        }
    }
    info
}

fn matroska_segment(segment: &[u8], info: &mut MediaInfo) {
    for (id, body) in elements(segment) {
        match id {
            INFO => {
                let mut scale = 1_000_000.0;
                let mut duration = None;
                for (id, body) in elements(body) {
                    match id {
                        TIMESTAMP_SCALE => {
                            scale = element_uint(body).map_or(scale, |scale| scale as f64)
                        }
                        DURATION => duration = element_float(body),
                        _ => {}
                    }
                }
                info.duration = duration.map(|duration| duration * scale / 1e9);
            }
            TRACKS => {
                for (id, entry) in elements(body) {
                    if id == TRACK_ENTRY {
                        matroska_track(entry, info);
                    }
                }
            }
            // The media data follows; the headers are done.
            CLUSTER => break,
            _ => {}
        }
    }
}

fn matroska_track(entry: &[u8], info: &mut MediaInfo) {
    let mut kind = None;
    let mut codec = None;
    let mut frame_ns = None;
    let mut video = Video::default();
    let mut audio = Audio::default();
    for (id, body) in elements(entry) {
        match id {
            TRACK_TYPE => kind = element_uint(body),
            CODEC_ID => codec = Some(matroska_codec(&String::from_utf8_lossy(body))),
            DEFAULT_DURATION => frame_ns = element_uint(body),
            VIDEO => {
                for (id, body) in elements(body) {
                    match id {
                        PIXEL_WIDTH => video.width = element_uint(body).map(|w| w as u32),
                        PIXEL_HEIGHT => video.height = element_uint(body).map(|h| h as u32),
                        _ => {}
                    }
                }
            }
            AUDIO => {
                for (id, body) in elements(body) {
                    match id {
                        SAMPLING_FREQUENCY => {
                            audio.sample_rate = element_float(body).map(|rate| rate as u32)
                        }
                        CHANNELS => audio.channels = element_uint(body).map(|c| c as u16),
                        BIT_DEPTH => audio.bits = element_uint(body).map(|b| b as u16),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    match kind {
        Some(1) if info.video.is_none() => {
            video.codec = codec;
            video.frame_rate = frame_ns.filter(|ns| *ns > 0).map(|ns| 1e9 / ns as f64);
            info.video = Some(video);
        }
        Some(2) if info.audio.is_none() => {
            audio.codec = codec;
            // Bit depth only says something for uncompressed and lossless audio.
            if !matches!(audio.codec.as_deref(), Some("PCM" | "FLAC")) {
                audio.bits = None;
            }
            info.audio = Some(audio);
        }
        _ => {}
    }
}

fn matroska_codec(id: &str) -> String {
    let name = match id.trim_end_matches('\0') {
        "V_MPEG4/ISO/AVC" => "H.264",
        "V_MPEGH/ISO/HEVC" => "H.265",
        "V_AV1" => "AV1",
        "V_VP9" => "VP9",
        "V_VP8" => "VP8",
        "V_THEORA" => "Theora",
        "V_PRORES" => "ProRes",
        "A_OPUS" => "Opus",
        "A_VORBIS" => "Vorbis",
        "A_FLAC" => "FLAC",
        "A_MPEG/L3" => "MP3",
        "A_AC3" => "AC-3",
        "A_EAC3" => "E-AC-3",
        "A_DTS" => "DTS",
        id if id.starts_with("A_AAC") => "AAC",
        id if id.starts_with("A_PCM") => "PCM",
        other => return other.to_owned(),
    };
    name.to_owned()
}

// ---- WAV ----

fn wav(bytes: &[u8]) -> MediaInfo {
    let mut audio = Audio::default();
    let mut byte_rate = None;
    let mut data = None;
    let mut at = 12;
    while let (Some(kind), Some(size)) = (bytes.get(at..at + 4), u32_le(bytes, at + 4)) {
        let body = bytes.get(at + 8..).unwrap_or_default();
        match kind {
            b"fmt " => {
                let mut format = u16_le(body, 0);
                if format == Some(0xfffe) {
                    // WAVE_FORMAT_EXTENSIBLE: the real format starts the sub-format GUID.
                    format = u16_le(body, 24);
                }
                audio.codec = Some(match format {
                    Some(1) => "PCM".to_owned(),
                    Some(3) => "PCM float".to_owned(),
                    Some(6) => "A-law".to_owned(),
                    Some(7) => "μ-law".to_owned(),
                    Some(0x55) => "MP3".to_owned(),
                    Some(other) => format!("0x{other:04x}"),
                    None => break,
                });
                audio.channels = u16_le(body, 2);
                audio.sample_rate = u32_le(body, 4);
                byte_rate = u32_le(body, 8);
                audio.bits = u16_le(body, 14).filter(|_| matches!(format, Some(1 | 3)));
            }
            // A file cut off in its data still has the size it was meant to have.
            b"data" => data = Some(size),
            _ => {}
        }
        if data.is_some() && audio.codec.is_some() {
            break;
        }
        at += 8 + size as usize + (size as usize & 1);
    }
    MediaInfo {
        duration: data
            .zip(byte_rate)
            .and_then(|(data, rate)| seconds(data.into(), rate.into())),
        audio: audio.codec.is_some().then_some(audio),
        ..MediaInfo::default()
    }
}

// ---- MP3 ----

/// An MPEG audio frame header.
struct Mp3Frame {
    mpeg1: bool,
    layer: u8,
    /// kbit/s.
    bitrate: u32,
    sample_rate: u32,
    channels: u16,
    /// Bytes, header included.
    length: usize,
}

impl Mp3Frame {
    fn samples(&self) -> u64 {
        match (self.layer, self.mpeg1) {
            (1, _) => 384,
            (3, false) => 576,
            _ => 1152,
        }
    }
}

fn mp3_frame(bytes: &[u8], at: usize) -> Option<Mp3Frame> {
    let header = u32_be(bytes, at)?;
    if header >> 21 != 0x7ff {
        return None;
    }
    let version = (header >> 19) & 3; // 3 = MPEG-1, 2 = MPEG-2, 0 = MPEG-2.5
    let layer = match (header >> 17) & 3 {
        3 => 1,
        2 => 2,
        1 => 3,
        _ => return None,
    };
    if version == 1 {
        return None;
    }
    let mpeg1 = version == 3;
    let bitrate_index = ((header >> 12) & 0xf) as usize;
    let rate_index = ((header >> 10) & 3) as usize;
    if bitrate_index == 0 || bitrate_index == 15 || rate_index == 3 {
        return None;
    }
    const V1: [[u32; 14]; 3] = [
        [
            32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
        ],
        [
            32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
        ],
        [
            32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
        ],
    ];
    const V2: [[u32; 14]; 2] = [
        [
            32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
        ],
        [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
    ];
    let bitrate = if mpeg1 {
        V1[layer as usize - 1][bitrate_index - 1]
    } else {
        V2[usize::from(layer != 1)][bitrate_index - 1]
    };
    let sample_rate = [44100, 48000, 32000][rate_index]
        >> match version {
            3 => 0,
            2 => 1,
            _ => 2,
        };
    let padding = ((header >> 9) & 1) as usize;
    let channels = if (header >> 6) & 3 == 3 { 1 } else { 2 };
    let length = if layer == 1 {
        (12 * bitrate as usize * 1000 / sample_rate as usize + padding) * 4
    } else {
        let per_frame = if layer == 3 && !mpeg1 { 72 } else { 144 };
        per_frame * bitrate as usize * 1000 / sample_rate as usize + padding
    };
    Some(Mp3Frame {
        mpeg1,
        layer,
        bitrate,
        sample_rate,
        channels,
        length,
    })
}

fn mp3(bytes: &[u8]) -> MediaInfo {
    let mut start = 0;
    if bytes.starts_with(b"ID3") {
        let size = bytes
            .get(6..10)
            .map(|size| {
                size.iter()
                    .fold(0usize, |n, b| (n << 7) | usize::from(b & 0x7f))
            })
            .unwrap_or(0);
        let footer = bytes.get(5).is_some_and(|flags| flags & 0x10 != 0);
        start = 10 + size + if footer { 10 } else { 0 };
    }
    // The first frame, allowing for padding after the tag.
    let Some((at, frame)) = (start..(start + 4096).min(bytes.len()))
        .find_map(|at| mp3_frame(bytes, at).map(|frame| (at, frame)))
    else {
        return MediaInfo::default();
    };
    let side_info = match (frame.mpeg1, frame.channels) {
        (true, 1) | (false, 2) => 17,
        (true, _) => 32,
        (false, _) => 9,
    };
    // A VBR file says how many frames it has in a Xing/Info or VBRI header.
    let xing = at + 4 + side_info;
    let frames = match bytes.get(xing..xing + 4) {
        Some(b"Xing" | b"Info") if u32_be(bytes, xing + 4).is_some_and(|flags| flags & 1 != 0) => {
            u32_be(bytes, xing + 8)
        }
        _ if bytes.get(at + 36..at + 40) == Some(b"VBRI") => u32_be(bytes, at + 36 + 14),
        _ => None,
    };
    let duration = match frames {
        Some(frames) => seconds(
            u64::from(frames) * frame.samples(),
            frame.sample_rate.into(),
        ),
        None => {
            // Constant bitrate: the size says the length. An ID3v1 tag at the end is no audio.
            let mut audio = bytes.len() - at;
            if bytes.len() >= 128 && bytes[bytes.len() - 128..].starts_with(b"TAG") {
                audio -= 128.min(audio);
            }
            seconds(audio as u64 * 8, u64::from(frame.bitrate) * 1000)
        }
    };
    MediaInfo {
        duration,
        audio: Some(Audio {
            codec: Some(match frame.layer {
                3 => "MP3".to_owned(),
                layer => format!("MPEG Layer {layer}"),
            }),
            sample_rate: Some(frame.sample_rate),
            channels: Some(frame.channels),
            bits: None,
        }),
        ..MediaInfo::default()
    }
}

// ---- FLAC ----

/// The sample rate, channels, bits and total samples in a STREAMINFO block body.
fn streaminfo(body: &[u8]) -> Option<(u32, u16, u16, u64)> {
    let b = body.get(10..18)?;
    let rate = (u32::from(b[0]) << 12) | (u32::from(b[1]) << 4) | (u32::from(b[2]) >> 4);
    let channels = u16::from((b[2] >> 1) & 7) + 1;
    let bits = ((u16::from(b[2] & 1) << 4) | u16::from(b[3] >> 4)) + 1;
    let total = (u64::from(b[3] & 0xf) << 32) | u64::from(u32_be(b, 4)?);
    Some((rate, channels, bits, total))
}

fn flac_audio(body: &[u8]) -> MediaInfo {
    let Some((rate, channels, bits, total)) = streaminfo(body) else {
        return MediaInfo::default();
    };
    MediaInfo {
        // Zero total samples means the encoder did not know.
        duration: (total > 0).then(|| seconds(total, rate.into())).flatten(),
        audio: Some(Audio {
            codec: Some("FLAC".to_owned()),
            sample_rate: Some(rate).filter(|rate| *rate > 0),
            channels: Some(channels),
            bits: Some(bits),
        }),
        ..MediaInfo::default()
    }
}

fn flac(bytes: &[u8]) -> MediaInfo {
    // STREAMINFO is always the first metadata block.
    match bytes.get(4) {
        Some(header) if header & 0x7f == 0 => flac_audio(bytes.get(8..).unwrap_or_default()),
        _ => MediaInfo::default(),
    }
}

// ---- Ogg ----

fn ogg(bytes: &[u8]) -> MediaInfo {
    // The first page holds the first stream's identification header.
    let Some(segments) = bytes.get(26).map(|n| usize::from(*n)) else {
        return MediaInfo::default();
    };
    let serial = u32_le(bytes, 14);
    let first = bytes.get(27 + segments..).unwrap_or_default();
    let (mut info, rate, skip) = if first.starts_with(b"\x01vorbis") {
        let rate = u32_le(first, 12);
        (
            audio_info("Vorbis", rate, first.get(11).map(|c| u16::from(*c))),
            rate,
            0,
        )
    } else if first.starts_with(b"OpusHead") {
        // Opus always counts in 48 kHz; the header's rate is the input's.
        let skip = u16_le(first, 10).unwrap_or(0);
        let rate = u32_le(first, 12).filter(|rate| *rate > 0);
        let channels = first.get(9).map(|c| u16::from(*c));
        (audio_info("Opus", rate, channels), Some(48_000), skip)
    } else if first.starts_with(b"\x7fFLAC") {
        let info = flac_audio(first.get(17..).unwrap_or_default());
        let rate = info.audio.as_ref().and_then(|audio| audio.sample_rate);
        (info, rate, 0)
    } else if first.starts_with(b"\x80theora") {
        let width = first
            .get(14..17)
            .map(|b| u32::from_be_bytes([0, b[0], b[1], b[2]]));
        let height = first
            .get(17..20)
            .map(|b| u32::from_be_bytes([0, b[0], b[1], b[2]]));
        let frame_rate = u32_be(first, 22)
            .zip(u32_be(first, 26))
            .filter(|(_, d)| *d > 0)
            .map(|(n, d)| f64::from(n) / f64::from(d));
        let info = MediaInfo {
            video: Some(Video {
                codec: Some("Theora".to_owned()),
                width,
                height,
                frame_rate,
            }),
            ..MediaInfo::default()
        };
        // Theora's granule positions encode key frames, not time.
        return info;
    } else {
        return MediaInfo::default();
    };
    // The last page of the same stream says how many samples there are.
    let granule = (0..bytes.len().saturating_sub(27)).rev().find_map(|at| {
        (bytes.get(at..at + 4) == Some(b"OggS") && u32_le(bytes, at + 14) == serial)
            .then(|| u64_le(bytes, at + 6))
            .flatten()
            .filter(|granule| *granule != u64::MAX)
    });
    if info.duration.is_none() {
        info.duration = granule
            .zip(rate)
            .and_then(|(granule, rate)| seconds(granule.saturating_sub(skip.into()), rate.into()));
    }
    info
}

fn audio_info(codec: &str, rate: Option<u32>, channels: Option<u16>) -> MediaInfo {
    MediaInfo {
        audio: Some(Audio {
            codec: Some(codec.to_owned()),
            sample_rate: rate,
            channels,
            bits: None,
        }),
        ..MediaInfo::default()
    }
}

/// `1:02:03`, `2:03`, `0:04` or, under ten seconds, `0:04.5`.
pub(crate) fn duration_text(seconds: f64) -> String {
    // Short sounds keep their tenths, unless they are whole seconds.
    if seconds < 9.95 && (seconds * 10.0).round() % 10.0 != 0.0 {
        return format!("0:{seconds:04.1}");
    }
    let total = seconds.round() as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp4_box(kind: &[u8], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    fn full(version_flags: u32, rest: &[u8]) -> Vec<u8> {
        let mut out = version_flags.to_be_bytes().to_vec();
        out.extend_from_slice(rest);
        out
    }

    fn track(
        handler: &[u8],
        entry: Vec<u8>,
        timescale: u32,
        duration: u32,
        frames: u32,
    ) -> Vec<u8> {
        let mdhd = mp4_box(
            b"mdhd",
            &full(
                0,
                &[
                    &[0; 8][..],
                    &timescale.to_be_bytes(),
                    &duration.to_be_bytes(),
                    &[0; 4],
                ]
                .concat(),
            ),
        );
        let hdlr = mp4_box(
            b"hdlr",
            &full(0, &[&[0; 4][..], handler, &[0; 12]].concat()),
        );
        let stsd = mp4_box(
            b"stsd",
            &full(0, &[&1u32.to_be_bytes()[..], &entry].concat()),
        );
        let stts = mp4_box(
            b"stts",
            &full(
                0,
                &[
                    &1u32.to_be_bytes()[..],
                    &frames.to_be_bytes(),
                    &1u32.to_be_bytes(),
                ]
                .concat(),
            ),
        );
        let stbl = mp4_box(b"stbl", &[stsd, stts].concat());
        let minf = mp4_box(b"minf", &stbl);
        mp4_box(b"trak", &mp4_box(b"mdia", &[mdhd, hdlr, minf].concat()))
    }

    #[test]
    fn mp4_tracks() {
        let mut video = vec![0; 78];
        video[24..26].copy_from_slice(&1920u16.to_be_bytes());
        video[26..28].copy_from_slice(&1080u16.to_be_bytes());
        let mut sound = vec![0; 28];
        sound[16..18].copy_from_slice(&2u16.to_be_bytes());
        sound[24..28].copy_from_slice(&(48_000u32 << 16).to_be_bytes());
        let mvhd = mp4_box(
            b"mvhd",
            &full(
                0,
                &[
                    &[0; 8][..],
                    &1000u32.to_be_bytes(),
                    &12_500u32.to_be_bytes(),
                ]
                .concat(),
            ),
        );
        let moov = mp4_box(
            b"moov",
            &[
                mvhd,
                track(b"vide", mp4_box(b"avc1", &video), 30_000, 375_000, 375),
                track(b"soun", mp4_box(b"mp4a", &sound), 48_000, 600_000, 586),
            ]
            .concat(),
        );
        let file = [
            mp4_box(b"ftyp", b"isom\0\0\0\0isom"),
            mp4_box(b"mdat", &[0; 64]),
            moov,
        ]
        .concat();
        assert_eq!(container(&file), Some(Container::Mp4));
        let info = info(Container::Mp4, &file);
        assert_eq!(info.duration, Some(12.5));
        let video = info.video.expect("video track");
        assert_eq!(video.codec.as_deref(), Some("H.264"));
        assert_eq!((video.width, video.height), (Some(1920), Some(1080)));
        assert_eq!(video.frame_rate, Some(30.0));
        let audio = info.audio.expect("audio track");
        assert_eq!(audio.codec.as_deref(), Some("AAC"));
        assert_eq!((audio.sample_rate, audio.channels), (Some(48_000), Some(2)));
        // HEIF pictures share the boxes but are no media.
        assert_eq!(container(&mp4_box(b"ftyp", b"heic\0\0\0\0mif1")), None);
    }

    fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
        assert!(body.len() < 127);
        [id, &[0x80 | body.len() as u8], body].concat()
    }

    #[test]
    fn matroska_tracks() {
        let header = element(&[0x1a, 0x45, 0xdf, 0xa3], &element(&[0x42, 0x82], b"webm"));
        let info = element(
            &[0x15, 0x49, 0xa9, 0x66],
            &[
                element(&[0x2a, 0xd7, 0xb1], &[0x0f, 0x42, 0x40]),
                element(&[0x44, 0x89], &90_500f64.to_be_bytes()),
            ]
            .concat(),
        );
        let video = element(
            &[0xae],
            &[
                element(&[0x83], &[1]),
                element(&[0x86], b"V_VP9"),
                element(&[0x23, 0xe3, 0x83], &40_000_000u32.to_be_bytes()),
                element(
                    &[0xe0],
                    &[
                        element(&[0xb0], &[0x05, 0x00]),
                        element(&[0xba], &[0x02, 0xd0]),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        );
        let audio = element(
            &[0xae],
            &[
                element(&[0x83], &[2]),
                element(&[0x86], b"A_OPUS"),
                element(
                    &[0xe1],
                    &[
                        element(&[0xb5], &48_000f32.to_be_bytes()),
                        element(&[0x9f], &[2]),
                    ]
                    .concat(),
                ),
            ]
            .concat(),
        );
        let tracks = element(&[0x16, 0x54, 0xae, 0x6b], &[video, audio].concat());
        // A segment of unknown size, as live recordings write it.
        let segment = [
            &[
                0x18, 0x53, 0x80, 0x67, 0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            ][..],
            &info,
            &tracks,
        ]
        .concat();
        let file = [header, segment].concat();
        assert_eq!(container(&file), Some(Container::Matroska));
        let info = super::info(Container::Matroska, &file);
        assert!(info.webm);
        assert_eq!(info.duration, Some(90.5));
        let video = info.video.expect("video track");
        assert_eq!(video.codec.as_deref(), Some("VP9"));
        assert_eq!((video.width, video.height), (Some(1280), Some(720)));
        assert_eq!(video.frame_rate, Some(25.0));
        let audio = info.audio.expect("audio track");
        assert_eq!(audio.codec.as_deref(), Some("Opus"));
        assert_eq!((audio.sample_rate, audio.channels), (Some(48_000), Some(2)));
    }

    #[test]
    fn wav_header() {
        let mut file = b"RIFF\0\0\0\0WAVE".to_vec();
        file.extend_from_slice(b"fmt \x10\0\0\0");
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&2u16.to_le_bytes());
        file.extend_from_slice(&44_100u32.to_le_bytes());
        file.extend_from_slice(&176_400u32.to_le_bytes());
        file.extend_from_slice(&4u16.to_le_bytes());
        file.extend_from_slice(&16u16.to_le_bytes());
        file.extend_from_slice(b"LIST\x04\0\0\0INFO");
        file.extend_from_slice(b"data");
        file.extend_from_slice(&352_800u32.to_le_bytes());
        file.extend_from_slice(&[0; 32]);
        assert_eq!(container(&file), Some(Container::Wav));
        let info = info(Container::Wav, &file);
        assert_eq!(info.duration, Some(2.0));
        let audio = info.audio.expect("audio");
        assert_eq!(audio.codec.as_deref(), Some("PCM"));
        assert_eq!(
            (audio.sample_rate, audio.channels, audio.bits),
            (Some(44_100), Some(2), Some(16))
        );
    }

    #[test]
    fn mp3_constant_and_variable_bitrate() {
        // MPEG-1 layer III, 128 kbit/s, 44.1 kHz, stereo: 417-byte frames.
        let header = [0xff, 0xfb, 0x90, 0x00];
        let mut frame = header.to_vec();
        frame.resize(417, 0);
        let mut file = b"ID3\x04\0\0\0\0\0\x0a".to_vec();
        file.extend_from_slice(&[0; 10]);
        for _ in 0..100 {
            file.extend_from_slice(&frame);
        }
        assert_eq!(container(&file), Some(Container::Mp3));
        let info = info(Container::Mp3, &file);
        let duration = info.duration.expect("duration");
        assert!((duration - 2.606).abs() < 0.01, "{duration}");
        let audio = info.audio.expect("audio");
        assert_eq!((audio.sample_rate, audio.channels), (Some(44_100), Some(2)));

        let mut xing = frame.clone();
        xing[36..40].copy_from_slice(b"Xing");
        xing[40..44].copy_from_slice(&1u32.to_be_bytes());
        xing[44..48].copy_from_slice(&1000u32.to_be_bytes());
        let file = [xing, frame].concat();
        let duration = super::info(Container::Mp3, &file)
            .duration
            .expect("duration");
        assert!((duration - 26.122).abs() < 0.01, "{duration}");
    }

    fn streaminfo_body(rate: u32, channels: u8, bits: u8, total: u64) -> Vec<u8> {
        let mut body = vec![0; 34];
        body[10] = (rate >> 12) as u8;
        body[11] = (rate >> 4) as u8;
        body[12] = ((rate & 0xf) as u8) << 4 | (channels - 1) << 1 | (bits - 1) >> 4;
        body[13] = ((bits - 1) & 0xf) << 4 | (total >> 32) as u8;
        body[14..18].copy_from_slice(&(total as u32).to_be_bytes());
        body
    }

    #[test]
    fn flac_streaminfo() {
        let file = [
            &b"fLaC\x80\0\0\x22"[..],
            &streaminfo_body(96_000, 2, 24, 288_000),
        ]
        .concat();
        assert_eq!(container(&file), Some(Container::Flac));
        let info = info(Container::Flac, &file);
        assert_eq!(info.duration, Some(3.0));
        let audio = info.audio.expect("audio");
        assert_eq!(
            (audio.sample_rate, audio.channels, audio.bits),
            (Some(96_000), Some(2), Some(24))
        );
    }

    fn ogg_page(serial: u32, granule: u64, body: &[u8]) -> Vec<u8> {
        let mut page = b"OggS\0\0".to_vec();
        page.extend_from_slice(&granule.to_le_bytes());
        page.extend_from_slice(&serial.to_le_bytes());
        page.extend_from_slice(&[0; 8]);
        page.push(1);
        page.push(body.len() as u8);
        page.extend_from_slice(body);
        page
    }

    #[test]
    fn ogg_opus() {
        let mut head = b"OpusHead\x01\x02".to_vec();
        head.extend_from_slice(&312u16.to_le_bytes());
        head.extend_from_slice(&44_100u32.to_le_bytes());
        head.extend_from_slice(&[0; 3]);
        let file = [
            ogg_page(7, 0, &head),
            ogg_page(7, 48_000, &[0; 16]),
            ogg_page(9, 999_999, &[0; 16]),
            ogg_page(7, 240_312, &[0; 16]),
        ]
        .concat();
        assert_eq!(container(&file), Some(Container::Ogg));
        let info = info(Container::Ogg, &file);
        assert_eq!(info.duration, Some(5.0));
        let audio = info.audio.expect("audio");
        assert_eq!(audio.codec.as_deref(), Some("Opus"));
        assert_eq!((audio.sample_rate, audio.channels), (Some(44_100), Some(2)));
    }

    #[test]
    fn damaged_files_give_what_they_have() {
        for container in [
            Container::Mp4,
            Container::Matroska,
            Container::Wav,
            Container::Mp3,
            Container::Flac,
            Container::Ogg,
        ] {
            for bytes in [
                &b""[..],
                b"RIFF",
                b"OggS\0\0",
                &[0xff; 64],
                &[0x1a, 0x45, 0xdf, 0xa3, 0xff],
            ] {
                let _ = info(container, bytes);
            }
        }
    }

    #[test]
    fn durations() {
        assert_eq!(duration_text(4.52), "0:04.5");
        assert_eq!(duration_text(4.0), "0:04");
        assert_eq!(duration_text(0.3), "0:00.3");
        assert_eq!(duration_text(83.4), "1:23");
        assert_eq!(duration_text(3723.0), "1:02:03");
    }
}
