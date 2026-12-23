//! Windows native output via one shared output stream and up to four mixer sinks.
//! Playback sources share immutable decoded PCM; looping never clones the sample buffer.
use super::{AudioResult, Channel, Clip, Output};
use rodio::{OutputStream, OutputStreamHandle, Sink, Source};
use std::time::Duration;

struct ClipSource {
    clip: Clip,
    position: usize,
    repeat: bool,
}
impl Iterator for ClipSource {
    type Item = f32;
    fn next(&mut self) -> Option<Self::Item> {
        if self.position == self.clip.samples.len() {
            if !self.repeat {
                return None;
            }
            self.position = 0;
        }
        let v = self.clip.samples[self.position];
        self.position += 1;
        Some(v)
    }
}
impl Source for ClipSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.clip.channels
    }
    fn sample_rate(&self) -> u32 {
        self.clip.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        if self.repeat {
            None
        } else {
            Some(Duration::from_secs_f64(self.clip.seconds()))
        }
    }
}

pub struct NativeOutput {
    // Drop sinks before the stream which owns the output device.
    sinks: [Option<Sink>; 4],
    handle: OutputStreamHandle,
    _stream: OutputStream,
}
impl NativeOutput {
    pub fn open() -> AudioResult<Self> {
        let (stream, handle) = OutputStream::try_default()?;
        Ok(Self {
            sinks: Default::default(),
            handle,
            _stream: stream,
        })
    }
}
impl Output for NativeOutput {
    fn play(&mut self, channel: Channel, clip: Clip, repeat: bool, volume: f32) -> AudioResult<()> {
        self.stop(channel);
        let sink = Sink::try_new(&self.handle)?;
        sink.set_volume(volume);
        let source = ClipSource {
            clip,
            position: 0,
            repeat,
        };
        if channel == Channel::Missile {
            sink.append(source.fade_in(Duration::from_millis(5)));
        } else {
            sink.append(source);
        }
        self.sinks[channel as usize] = Some(sink);
        Ok(())
    }
    fn stop(&mut self, channel: Channel) {
        if let Some(sink) = self.sinks[channel as usize].take() {
            sink.stop();
        }
    }
    fn busy(&self, channel: Channel) -> bool {
        self.sinks[channel as usize]
            .as_ref()
            .is_some_and(|s| !s.empty())
    }
    fn set_volume(&mut self, channel: Channel, volume: f32) {
        if let Some(sink) = self.sinks[channel as usize].as_ref() {
            sink.set_volume(volume);
        }
    }
}
