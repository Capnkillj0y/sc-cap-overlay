//! Decode only our existing signed PCM WAV and MP3 audio assets.
//! No gain normalization, EQ, resynthesis or pitch changes on recorded clips.
use std::{
    f64::consts::TAU,
    fs::File,
    io::{Cursor, Read, Write},
    path::Path,
    sync::Arc,
};
use symphonia::core::{
    audio::SampleBuffer, codecs::DecoderOptions, errors::Error as DecodeError,
    formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint,
};

pub type AudioResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;
const MAX_FILE: usize = 16_000_000;
const MAX_PACK: usize = 4_000_000;
const MAX_TONE: usize = 1_500_000;
const MAX_SECONDS: u32 = 30;
#[derive(Clone, Debug)]
pub struct Clip {
    pub samples: Arc<[f32]>,
    pub rate: u32,
    pub channels: u16,
}
impl Clip {
    fn new(samples: Vec<f32>, rate: u32, channels: u16) -> AudioResult<Self> {
        if !(1..=2).contains(&channels)
            || !(8000..=192000).contains(&rate)
            || samples.is_empty()
            || samples.len() % channels as usize != 0
            || samples.len() > (rate * u32::from(channels) * MAX_SECONDS) as usize
            || samples.iter().any(|x| !x.is_finite())
        {
            return Err("Unsupported or invalid audio clip".into());
        }
        Ok(Self {
            samples: samples.into(),
            rate,
            channels,
        })
    }
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels as usize
    }
    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.rate as f64
    }
}
fn read_limited(path: &Path, limit: usize) -> AudioResult<Vec<u8>> {
    let mut data = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > limit {
        return Err("Audio file exceeds size limit".into());
    }
    Ok(data)
}
fn wav(bytes: Vec<u8>, tone: bool) -> AudioResult<Clip> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes))?;
    let spec = reader.spec();
    if spec.bits_per_sample != 16
        || spec.sample_format != hound::SampleFormat::Int
        || !(1..=2).contains(&spec.channels)
        || !(8000..=192000).contains(&spec.sample_rate)
        || reader.duration() > spec.sample_rate * MAX_SECONDS
    {
        return Err("Expected a short 16-bit PCM WAV clip".into());
    }
    if tone && (spec.channels != 1 || spec.sample_rate != 48000 || reader.duration() < 4800) {
        return Err("Expected mono 16-bit PCM at 48 kHz, at least 100 ms".into());
    }
    let expected = reader.len() as usize;
    let samples = reader
        .samples::<i16>()
        .map(|x| x.map(|v| f32::from(v) / 32768.0))
        .collect::<Result<Vec<_>, _>>()?;
    if samples.len() != expected {
        return Err("Incomplete PCM clip".into());
    }
    Clip::new(samples, spec.sample_rate, spec.channels)
}
fn mp3(bytes: Vec<u8>) -> AudioResult<Clip> {
    let stream = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions {
                enable_gapless: true,
                ..Default::default()
            },
            &MetadataOptions::default(),
        )?
        .format;
    let track = format.default_track().ok_or("No audio track")?;
    let track_id = track.id;
    let mut decoder =
        symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;
    let mut samples = Vec::new();
    let mut spec = None;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(DecodeError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = decoder.decode(&packet)?;
        let signal = *decoded.spec();
        let channels = signal.channels.count();
        let rate = signal.rate;
        if !(1..=2).contains(&channels) || !(8000..=192000).contains(&rate) {
            return Err("Unsupported MP3 format".into());
        }
        if spec.is_some_and(|old| old != (rate, channels)) {
            return Err("MP3 format changed".into());
        }
        spec = Some((rate, channels));
        let mut sample_buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, signal);
        sample_buffer.copy_interleaved_ref(decoded);
        if samples.len() + sample_buffer.samples().len()
            > rate as usize * channels * MAX_SECONDS as usize
        {
            return Err("Decoded MP3 exceeds duration limit".into());
        }
        samples.extend_from_slice(sample_buffer.samples());
    }
    let (rate, channels) = spec.ok_or("Empty MP3")?;
    Clip::new(samples, rate, channels as u16)
}
pub fn read_clip(path: &Path) -> AudioResult<Clip> {
    let bytes = read_limited(path, MAX_FILE)?;
    match path.extension().and_then(|e| e.to_str()) {
        Some("wav") => wav(bytes, false),
        Some("mp3") => mp3(bytes),
        _ => Err("Unsupported audio file type".into()),
    }
}

/// Validate fixed members in memory. Never extract paths from user ZIP archives.
pub fn read_tone_pack(data: &[u8]) -> AudioResult<[Clip; 2]> {
    if data.len() > MAX_PACK {
        return Err("Tone pack too large".into());
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(data))?;
    fn member(archive: &mut zip::ZipArchive<Cursor<&[u8]>>, key: &str) -> AudioResult<Clip> {
        let entry = archive.by_name(key)?;
        if entry.size() > MAX_TONE as u64 {
            return Err("Tone clip too large".into());
        }
        let mut data = Vec::new();
        entry.take(MAX_TONE as u64 + 1).read_to_end(&mut data)?;
        if data.len() > MAX_TONE {
            return Err("Tone clip too large".into());
        }
        wav(data, true)
    }
    Ok([
        member(&mut archive, "tones/Lock.wav")?,
        member(&mut archive, "tones/Inbound.wav")?,
    ])
}
pub fn load_tone_pack(path: &Path) -> AudioResult<[Clip; 2]> {
    read_tone_pack(&read_limited(path, MAX_PACK)?)
}
pub fn install_tone_pack(source: &Path, folder: &Path) -> AudioResult<[Clip; 2]> {
    let data = read_limited(source, MAX_PACK)?;
    let tones = read_tone_pack(&data)?;
    std::fs::create_dir_all(folder)?;
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    temp.write_all(&data)?;
    temp.as_file().sync_all()?;
    temp.persist(folder.join("RWR-Tones.zip"))?;
    Ok(tones)
}

/// Exact same synthesized *fallback* algorithm as the Python version.
/// Imported recordings remain preferred and are never synthesized or normalized.
pub fn fallback_tone(fast: bool) -> Clip {
    let length = if fast { 3950 } else { 12800 };
    let mut samples = Vec::with_capacity(length * 2);
    for (freq, weights) in [
        (561.0, [1.0, 0.45, 0.32, 0.62]),
        (425.0, [1.0, 0.45, 0.12, 0.34]),
    ] {
        let signal: Vec<f64> = (0..length)
            .map(|i| {
                let phase = TAU * freq * i as f64 / 48000.0;
                [1, 3, 5, 7]
                    .into_iter()
                    .zip(weights)
                    .map(|(n, w)| w * (f64::from(n) * phase).sin())
                    .sum()
            })
            .collect();
        let mean = signal.iter().sum::<f64>() / length as f64;
        let std = (signal.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / length as f64).sqrt();
        for (i, value) in signal.into_iter().enumerate() {
            let envelope = (i.min(length - 1 - i) as f64 / 48000.0 / 0.003).clamp(0.0, 1.0);
            let pcm = (envelope * value * 0.129 / std * 32767.0) as i16;
            samples.push(f32::from(pcm) / 32768.0);
        }
    }
    Clip::new(samples, 48000, 1).expect("fallback tone has fixed valid format")
}
