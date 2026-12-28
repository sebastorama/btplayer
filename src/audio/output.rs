use super::{Decoded, Renderer};
use anyhow::{Context, Result, bail};
use cpal::{
    Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::sync::{Arc, Mutex};

struct Command {
    playing: bool,
    speed: f64,
    pitch: f64,
}

#[derive(Default)]
struct Playback {
    position: f64,
    ended: bool,
    volume: f32,
    pending: Option<Command>,
}

pub struct Audio {
    _stream: Stream,
    playback: Arc<Mutex<Playback>>,
}

impl Audio {
    pub fn new(decoded: Decoded) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("No audio output device")?;
        let default = device.default_output_config()?;
        let format = default.sample_format();
        let config = default.config();
        let renderer = Renderer::new(decoded, config.sample_rate.0)?;
        let playback = Arc::new(Mutex::new(Playback::default()));
        let stream = match format {
            SampleFormat::F32 => output::<f32>(&device, &config, renderer, playback.clone()),
            SampleFormat::I16 => output::<i16>(&device, &config, renderer, playback.clone()),
            SampleFormat::I32 => output::<i32>(&device, &config, renderer, playback.clone()),
            SampleFormat::U16 => output::<u16>(&device, &config, renderer, playback.clone()),
            SampleFormat::F64 => output::<f64>(&device, &config, renderer, playback.clone()),
            _ => bail!("Unsupported audio output format {format}"),
        }?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            playback,
        })
    }

    pub fn sync(&mut self, position: f64, playing: bool, speed: f64, pitch: f64, volume: f32) {
        let mut playback = self.playback.lock().unwrap();
        playback.position = position;
        playback.ended = false;
        playback.volume = volume;
        playback.pending = Some(Command {
            playing,
            speed,
            pitch,
        });
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.playback.lock().unwrap().volume = volume;
    }

    pub fn position(&self) -> f64 {
        self.playback.lock().unwrap().position
    }

    pub fn ended(&self) -> bool {
        self.playback.lock().unwrap().ended
    }
}

fn output<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: &StreamConfig,
    mut renderer: Renderer,
    playback: Arc<Mutex<Playback>>,
) -> Result<Stream> {
    let channels = usize::from(config.channels);
    let stream = device.build_output_stream(
        config,
        move |samples: &mut [T], _| {
            // Never wait for the UI on the device's audio thread.
            if let Ok(mut state) = playback.try_lock() {
                if let Some(command) = state.pending.take() {
                    renderer.sync(
                        state.position,
                        command.playing,
                        command.speed,
                        command.pitch,
                        state.volume,
                    );
                } else {
                    renderer.set_volume(state.volume);
                }
            }
            samples.fill(T::EQUILIBRIUM);
            for frame in samples.chunks_exact_mut(channels) {
                let Some([left, right]) = renderer.next_frame() else {
                    break;
                };
                if channels == 1 {
                    frame[0] = T::from_sample((left + right) * 0.5);
                } else {
                    frame[0] = T::from_sample(left);
                    frame[1] = T::from_sample(right);
                }
            }
            if let Ok(mut state) = playback.try_lock()
                && state.pending.is_none()
            {
                state.position = renderer.position();
                state.ended = renderer.ended();
            }
        },
        |error| eprintln!("Audio output failed: {error}"),
        None,
    )?;
    Ok(stream)
}
