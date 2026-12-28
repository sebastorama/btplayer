use super::{Video, VideoEvent};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

thread_local! {
    static CONTROL_DIR: tempfile::TempDir = tempfile::tempdir().unwrap();
}

fn socket_path() -> PathBuf {
    CONTROL_DIR.with(|dir| dir.path().join("control"))
}

pub(super) fn headless(mpv: &mut Command) {
    mpv.arg("--vo=null")
        .arg(format!("--input-ipc-server={}", socket_path().display()));
}

fn clip_with_audio() -> Result<tempfile::NamedTempFile> {
    let clip = tempfile::Builder::new().suffix(".mkv").tempfile()?;
    let status = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y"])
        .args(["-f", "lavfi", "-i", "color=s=32x32:r=25"])
        .args(["-f", "lavfi", "-i", "anullsrc"])
        .args(["-t", "10", "-c:v", "ffv1", "-c:a", "pcm_s16le"])
        .arg(clip.path())
        .status()?;
    ensure!(
        status.success(),
        "ffmpeg failed to create the video fixture"
    );
    Ok(clip)
}

// A second mpv client can inspect playback and send keys like a user.
fn mpv(command: Value) -> Result<Value> {
    let mut socket = UnixStream::connect(socket_path())?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    writeln!(socket, "{}", json!({"command": command}))?;
    for line in BufReader::new(socket).lines() {
        let response: Value = serde_json::from_str(&line?)?;
        if response.get("error").is_some() {
            ensure!(response["error"] == "success", "{response}");
            return Ok(response["data"].clone());
        }
    }
    anyhow::bail!("mpv closed before replying")
}

fn video_time() -> Result<f64> {
    let seconds = mpv(json!(["get_property", "time-pos"]))?;
    Ok(seconds.as_f64().unwrap())
}

#[test]
fn video_opens_paused_with_its_audio_track_disabled() -> Result<()> {
    let clip = clip_with_audio()?;
    let _video = Video::open(clip.path())?;

    assert_eq!(mpv(json!(["get_property", "pause"]))?, true);
    assert_eq!(mpv(json!(["get_property", "aid"]))?, false);
    assert_eq!(mpv(json!(["get_property", "video-format"]))?, "ffv1");
    Ok(())
}

fn wait_until(mut ready: impl FnMut() -> Result<bool>) -> Result<()> {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while !ready()? {
        ensure!(
            std::time::Instant::now() < deadline,
            "mpv did not reach the expected state"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

#[test]
fn video_follows_audio_when_playback_starts_and_then_seeks_while_paused() -> Result<()> {
    let clip = clip_with_audio()?;
    let mut video = Video::open(clip.path())?;
    assert_eq!(mpv(json!(["get_property", "pause"]))?, true);
    assert_eq!(mpv(json!(["get_property", "speed"]))?, 1.0);

    video.sync(1.0, true, 0.5);
    wait_until(|| Ok(mpv(json!(["get_property", "pause"]))? == false))?;
    assert_eq!(mpv(json!(["get_property", "speed"]))?, 0.5);

    video.sync(6.0, false, 0.75);
    wait_until(|| Ok((5.8..6.2).contains(&video_time()?)))?;
    assert_eq!(mpv(json!(["get_property", "pause"]))?, true);
    assert_eq!(mpv(json!(["get_property", "speed"]))?, 0.75);
    Ok(())
}

#[test]
fn space_requests_a_toggle_without_starting_video_on_its_own() -> Result<()> {
    let clip = clip_with_audio()?;
    let mut video = Video::open(clip.path())?;
    assert!(video.poll(0.0, false, 1.0)?.is_empty());

    mpv(json!(["keypress", "SPACE"]))?;
    let mut events = Vec::new();
    wait_until(|| {
        events.extend(video.poll(0.0, false, 1.0)?);
        Ok(!events.is_empty())
    })?;
    assert_eq!(events, [VideoEvent::Toggle]);
    assert_eq!(mpv(json!(["get_property", "pause"]))?, true);
    Ok(())
}

#[test]
fn double_click_switches_the_video_to_fullscreen() -> Result<()> {
    let clip = clip_with_audio()?;
    let _video = Video::open(clip.path())?;
    assert_eq!(mpv(json!(["get_property", "fullscreen"]))?, false);

    mpv(json!(["keypress", "MBTN_LEFT_DBL"]))?;
    wait_until(|| Ok(mpv(json!(["get_property", "fullscreen"]))? == true))
}

#[test]
fn closing_video_only_reports_closed_and_the_clip_can_reopen_during_playback() -> Result<()> {
    let clip = clip_with_audio()?;
    let mut video = Video::open(clip.path())?;
    video.sync(2.0, true, 1.0);
    wait_until(|| Ok(mpv(json!(["get_property", "pause"]))? == false))?;

    mpv(json!(["keypress", "CLOSE_WIN"]))?;
    let mut events = Vec::new();
    wait_until(|| {
        events.extend(video.poll(2.0, true, 1.0)?);
        Ok(!events.is_empty())
    })?;
    assert_eq!(events, [VideoEvent::Closed]);
    drop(video);

    let mut reopened = Video::open(clip.path())?;
    reopened.sync(4.0, true, 1.0);
    wait_until(|| Ok(mpv(json!(["get_property", "pause"]))? == false))
}

#[test]
fn polling_brings_lagging_video_back_to_the_audio_position() -> Result<()> {
    let clip = clip_with_audio()?;
    let mut video = Video::open(clip.path())?;
    let speed = 0.5;
    video.sync(0.0, true, speed);
    wait_until(|| Ok(mpv(json!(["get_property", "pause"]))? == false))?;
    assert!(video_time()? < 2.0);

    let audio_position = 6.0;
    wait_until(|| {
        assert!(video.poll(audio_position, true, speed)?.is_empty());
        Ok((5.8..6.5).contains(&video_time()?))
    })?;
    assert_eq!(mpv(json!(["get_property", "pause"]))?, false);
    assert_eq!(mpv(json!(["get_property", "speed"]))?, speed);
    Ok(())
}
