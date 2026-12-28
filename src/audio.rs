use anyhow::{Context, Result, ensure};
use std::{path::Path, process::Command};

#[cfg(test)]
mod tests;

const INPUT_RATE: u32 = 48_000;
const FRAME_BYTES: usize = 8;

pub struct Decoded {
    pub duration: f64,
    pub peaks: Vec<f32>,
    pub has_video: bool,
    pcm: Vec<u8>,
}

fn stereo(frame: &[u8]) -> [f32; 2] {
    let left = f32::from_le_bytes(frame[..4].try_into().unwrap());
    let right = f32::from_le_bytes(frame[4..8].try_into().unwrap());
    [left, right]
}

pub fn decode(path: &Path) -> Result<Decoded> {
    let output = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:a:0",
            "-ac",
            "2",
            "-ar",
            &INPUT_RATE.to_string(),
            "-f",
            "f32le",
            "-",
        ])
        .output()
        .context("Could not run ffmpeg")?;
    let pcm = output.stdout;
    let frames = pcm.len() / FRAME_BYTES;
    ensure!(
        output.status.success() && frames > 0,
        "Cannot decode audio: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let duration = frames as f64 / INPUT_RATE as f64;
    let bucket = frames.div_ceil(1800) * FRAME_BYTES;
    let mut peaks = Vec::new();
    for chunk in pcm.chunks(bucket) {
        let mut energy = 0.0;
        let (chunk_frames, _) = chunk.as_chunks::<FRAME_BYTES>();
        for frame in chunk_frames {
            let [left, right] = stereo(frame);
            energy += left * left + right * right;
        }
        let sample_count = chunk.len() / size_of::<f32>();
        let mean_square = energy / sample_count as f32;
        peaks.push(mean_square.sqrt());
    }
    let maximum = peaks.iter().copied().fold(0.0, f32::max);
    if maximum > 0.0 {
        for peak in &mut peaks {
            *peak /= maximum;
        }
    }
    // Uppercase V selects real video streams, excluding embedded album art.
    let streams = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "V:0",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
            "-i",
        ])
        .arg(path)
        .output()
        .context("Could not run ffprobe")?;
    let has_video = !streams.stdout.is_empty();
    Ok(Decoded {
        duration,
        peaks,
        has_video,
        pcm,
    })
}

mod bungee;

pub struct Renderer {
    decoded: Decoded,
    bungee: bungee::Bungee,
    output_rate: u32,
    playing: bool,
    volume: f32,
    start: f64,
    speed: f64,
    frame: usize,
    frame_count: usize,
}

impl Renderer {
    pub fn new(decoded: Decoded, output_rate: u32) -> Result<Self> {
        ensure!(
            (8_000..=192_000).contains(&output_rate),
            "Unsupported output rate"
        );
        let bungee = bungee::Bungee::new(output_rate)?;
        Ok(Self {
            decoded,
            bungee,
            output_rate,
            volume: 1.0,
            playing: false,
            start: 0.0,
            speed: 1.0,
            frame: 0,
            frame_count: 0,
        })
    }

    pub fn sync(&mut self, position: f64, playing: bool, speed: f64, pitch: f64, volume: f32) {
        // NaN is a Bungee flush signal, never a valid playback control.
        if !position.is_finite() || !speed.is_finite() || !pitch.is_finite() {
            return;
        }
        let pitch_ratio = 2.0_f64.powf(pitch.clamp(-12.5, 12.5) / 12.0);
        let start = position.clamp(0.0, self.decoded.duration);
        self.playing = playing;
        self.set_volume(volume);
        self.start = start;
        self.frame = 0;
        self.speed = speed.clamp(0.25, 1.5);
        if !playing {
            return;
        }
        self.bungee.restart(start, self.speed, pitch_ratio);
        let remaining = self.decoded.duration - start;
        let duration = remaining / self.speed;
        self.frame_count = (duration * f64::from(self.output_rate)).round() as usize;
    }

    pub fn set_volume(&mut self, volume: f32) {
        if !volume.is_finite() {
            return;
        }
        self.volume = volume.clamp(0.0, 1.0);
    }

    pub fn position(&self) -> f64 {
        if self.ended() {
            return self.decoded.duration;
        }
        let elapsed = self.frame as f64 / f64::from(self.output_rate);
        let progress = elapsed * self.speed;
        self.start + progress
    }

    pub fn ended(&self) -> bool {
        let complete = self.frame >= self.frame_count;
        self.playing && complete
    }

    pub fn next_frame(&mut self) -> Option<[f32; 2]> {
        if !self.playing || self.ended() {
            return None;
        }
        self.frame += 1;
        let frame = self.bungee.next_frame(&self.decoded.pcm);
        Some(frame.map(|sample| (sample * self.volume).clamp(-1.0, 1.0)))
    }
}

mod output;
pub use output::Audio;
