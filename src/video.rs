use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

const DRIFT_CHECK_INTERVAL: Duration = Duration::from_millis(500);
const MAX_DRIFT_SECONDS: f64 = 0.15;

#[derive(Debug, PartialEq, Eq)]
pub enum VideoEvent {
    Toggle,
    Closed,
}

pub struct Video {
    child: Child,
    ipc: BufReader<UnixStream>,
    line: Vec<u8>,
    pending: Vec<u8>,
    last_check: Instant,
}

impl Video {
    pub fn open(path: &Path) -> Result<Self> {
        // Pass one end of a private socket pair to mpv as file descriptor 0.
        let (ipc, child_socket) = UnixStream::pair()?;
        ipc.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut mpv = Command::new("mpv");
        mpv.stdin(OwnedFd::from(child_socket)).args([
            "--no-config",
            "--no-terminal",
            "--input-ipc-client=fd://0",
            "--no-audio",
            "--input-default-bindings=no",
            "--input-conf=memory://SPACE script-message bt-toggle\nMBTN_LEFT_DBL cycle fullscreen\nCLOSE_WIN quit",
            "--pause",
            "--keep-open",
            "--no-osc",
            "--autofit-larger=60%x60%",
            "--osd-level=0",
        ]);
        #[cfg(test)]
        tests::headless(&mut mpv);
        let child = mpv
            .arg("--")
            .arg(path)
            .spawn()
            .context("Could not start mpv")?;
        drop(mpv);

        let mut video = Self {
            child,
            ipc: BufReader::new(ipc),
            line: Vec::new(),
            pending: Vec::new(),
            last_check: Instant::now(),
        };
        let mut line = String::new();
        loop {
            line.clear();
            let bytes = video.ipc.read_line(&mut line).context("Waiting for mpv")?;
            ensure!(bytes > 0, "mpv could not open the video");
            let message: Value = serde_json::from_str(&line)?;
            if message["event"] == "playback-restart" {
                video.ipc.get_mut().set_nonblocking(true)?;
                return Ok(video);
            }
        }
    }

    pub fn sync(&mut self, position: f64, playing: bool, speed: f64) {
        self.last_check = Instant::now();
        self.command(json!(["set_property", "speed", speed]));
        self.command(json!(["set_property", "pause", !playing]));
        self.command(json!(["seek", position, "absolute+exact"]));
    }

    fn command(&mut self, command: Value) {
        writeln!(self.pending, "{}", json!({"command": command})).unwrap();
        self.flush();
    }

    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        if let Ok(sent) = self.ipc.get_mut().write(&self.pending) {
            self.pending.drain(..sent);
        }
    }

    pub fn poll(&mut self, position: f64, playing: bool, speed: f64) -> Result<Vec<VideoEvent>> {
        if playing && self.last_check.elapsed() >= DRIFT_CHECK_INTERVAL {
            self.last_check = Instant::now();
            self.command(json!(["get_property", "time-pos"]));
        }
        self.flush();
        let mut events = Vec::new();
        loop {
            match self.ipc.read_until(b'\n', &mut self.line) {
                Ok(0) => {
                    events.push(VideoEvent::Closed);
                    break;
                }
                Err(error) if error.kind() == ErrorKind::ConnectionReset => {
                    events.push(VideoEvent::Closed);
                    break;
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) => return Err(error.into()),
                Ok(_) => {}
            }
            let message: Value = serde_json::from_slice(&self.line)?;
            self.line.clear();
            if message["event"] == "client-message" && message["args"][0] == "bt-toggle" {
                events.push(VideoEvent::Toggle);
            }
            // Only the time-pos query returns a number.
            if let Some(video_position) = message["data"].as_f64() {
                let drift = (video_position - position).abs();
                if drift > MAX_DRIFT_SECONDS {
                    self.sync(position, playing, speed);
                }
            }
        }
        Ok(events)
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests;
