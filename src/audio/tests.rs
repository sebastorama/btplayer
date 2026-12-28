use super::*;
use std::process::Command;
use tempfile::tempdir;

fn make_tone(path: &Path, frequency_hz: u32, duration: f64) {
    let tone = format!("sine=frequency={frequency_hz}:sample_rate=44100:duration={duration}");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", &tone])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn decoding_a_mono_recording_preserves_its_duration_and_produces_a_normalized_waveform() {
    let folder = tempdir().unwrap();
    let recording = folder.path().join("Guitarra acústica.wav");
    make_tone(&recording, 440, 0.5);

    let decoded = decode(&recording).unwrap();

    assert_eq!(decoded.duration, 0.5);
    assert!(!decoded.has_video);
    assert_eq!(decoded.peaks.iter().copied().reduce(f32::max), Some(1.0));
}

#[test]
fn decoding_a_video_marks_it_as_having_video() {
    let folder = tempdir().unwrap();
    let video = folder.path().join("lesson.mkv");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=s=32x32:d=1",
            "-f",
            "lavfi",
            "-i",
            "sine=duration=1",
            "-c:a",
            "pcm_s16le",
            "-c:v",
            "ffv1",
        ])
        .arg(&video)
        .status()
        .unwrap();
    assert!(status.success());

    assert!(decode(&video).unwrap().has_video);
}

#[test]
fn quarter_speed_stretches_a_quarter_second_to_one_second_without_lowering_pitch() {
    let folder = tempdir().unwrap();
    let concert_a = folder.path().join("A4.wav");
    make_tone(&concert_a, 440, 0.25);
    let mut renderer = Renderer::new(decode(&concert_a).unwrap(), 48_000).unwrap();

    renderer.sync(0.0, true, 0.25, 0.0, 1.0);
    let output: Vec<_> = std::iter::from_fn(|| renderer.next_frame()).collect();

    assert_eq!(output.len(), 48_000);
    let middle = &output[12_000..36_000];
    let rising_edges = middle
        .windows(2)
        .filter(|pair| pair[0][0] < 0.0 && pair[1][0] >= 0.0)
        .count();
    assert!(
        (218..=222).contains(&rising_edges),
        "Expected 220 cycles, heard {rising_edges}"
    );
}

#[test]
fn raising_an_octave_at_half_speed_doubles_duration_and_pitch_at_44100_hz() {
    let folder = tempdir().unwrap();
    let a3 = folder.path().join("A3.wav");
    make_tone(&a3, 220, 0.5);
    let mut renderer = Renderer::new(decode(&a3).unwrap(), 44_100).unwrap();

    renderer.sync(0.0, true, 0.5, 12.0, 1.0);
    let output: Vec<_> = std::iter::from_fn(|| renderer.next_frame()).collect();

    assert_eq!(output.len(), 44_100);
    let middle = &output[11_025..33_075];
    let rising_edges = middle
        .windows(2)
        .filter(|pair| pair[0][0] < 0.0 && pair[1][0] >= 0.0)
        .count();
    assert!(
        (218..=222).contains(&rising_edges),
        "Expected 220 cycles, heard {rising_edges}"
    );
}

#[test]
fn seeking_into_a_note_discards_the_old_grain_and_plays_only_the_remaining_audio() {
    let folder = tempdir().unwrap();
    let delayed_note = folder.path().join("delayed.wav");
    let status = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=0.25,adelay=250:all=1",
        ])
        .arg(&delayed_note)
        .status()
        .unwrap();
    assert!(status.success());
    let mut renderer = Renderer::new(decode(&delayed_note).unwrap(), 48_000).unwrap();
    renderer.sync(0.0, true, 1.0, 0.0, 1.0);
    assert_eq!(renderer.next_frame(), Some([0.0, 0.0]));

    renderer.sync(0.3, true, 1.0, 0.0, 1.0);
    let output: Vec<_> = std::iter::from_fn(|| renderer.next_frame()).collect();

    assert_eq!(output.len(), 9_600);
    assert!(output[..120].iter().any(|frame| frame[0] > 0.05));
}

#[test]
fn pausing_stops_the_audio_clock_until_playback_restarts() {
    let folder = tempdir().unwrap();
    let recording = folder.path().join("paused.wav");
    make_tone(&recording, 440, 0.5);
    let mut renderer = Renderer::new(decode(&recording).unwrap(), 48_000).unwrap();
    renderer.sync(0.25, false, 0.5, 0.0, 1.0);
    assert_eq!(renderer.next_frame(), None);
    assert_eq!(renderer.position(), 0.25);
    assert!(!renderer.ended());

    renderer.sync(0.25, true, 0.5, 0.0, 1.0);
    for _ in 0..12_000 {
        assert!(renderer.next_frame().is_some());
    }
    assert_eq!(renderer.position(), 0.375);
    while renderer.next_frame().is_some() {}
    assert!(renderer.ended());
    assert_eq!(renderer.position(), 0.5);
}

#[test]
fn muting_keeps_advancing_the_source_position() {
    let folder = tempdir().unwrap();
    let recording = folder.path().join("volume.wav");
    make_tone(&recording, 440, 0.25);
    let mut renderer = Renderer::new(decode(&recording).unwrap(), 48_000).unwrap();
    renderer.sync(0.0, true, 1.0, 0.0, 1.0);
    assert!((0..1000).any(|_| renderer.next_frame().unwrap()[0] > 0.05));

    renderer.sync(0.0, true, 1.0, 0.0, 0.0);

    for _ in 0..6_000 {
        assert_eq!(renderer.next_frame(), Some([0.0, 0.0]));
    }
    assert_eq!(renderer.position(), 0.125);
}

#[test]
#[ignore = "requires an output device or ALSA null sink"]
fn output_clock_reaches_the_end_of_a_muted_track() {
    use std::time::{Duration, Instant};

    let folder = tempdir().unwrap();
    let recording = folder.path().join("output.wav");
    make_tone(&recording, 440, 0.25);
    let mut audio = Audio::new(decode(&recording).unwrap()).unwrap();
    assert!(!audio.ended());
    assert_eq!(audio.position(), 0.0);

    audio.sync(0.0, true, 0.25, 0.0, 0.0);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !audio.ended() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(audio.ended());
    assert_eq!(audio.position(), 0.25);
}

#[test]
fn turning_up_the_volume_mid_note_keeps_the_playhead_in_place() {
    let folder = tempdir().unwrap();
    let recording = folder.path().join("muted.wav");
    make_tone(&recording, 440, 0.5);
    let mut renderer = Renderer::new(decode(&recording).unwrap(), 48_000).unwrap();
    renderer.sync(0.0, true, 0.25, 0.0, 0.0);
    for _ in 0..24_000 {
        assert_eq!(renderer.next_frame(), Some([0.0, 0.0]));
    }
    assert_eq!(renderer.position(), 0.125);

    renderer.set_volume(1.0);

    assert_eq!(renderer.position(), 0.125);
    assert!((0..120).any(|_| renderer.next_frame().unwrap()[0] > 0.05));
}

#[test]
#[ignore = "requires an output device or ALSA null sink"]
fn changing_output_volume_does_not_resume_or_seek_a_paused_track() {
    let folder = tempdir().unwrap();
    let recording = folder.path().join("output-volume.wav");
    make_tone(&recording, 440, 0.5);
    let mut audio = Audio::new(decode(&recording).unwrap()).unwrap();
    audio.sync(0.25, false, 1.0, 0.0, 0.0);
    assert_eq!(audio.position(), 0.25);

    audio.set_volume(0.6);

    assert_eq!(audio.position(), 0.25);
    assert!(!audio.ended());
}

#[test]
fn non_finite_controls_leave_the_last_valid_position_intact() {
    let folder = tempdir().unwrap();
    let recording = folder.path().join("controls.wav");
    make_tone(&recording, 440, 0.5);
    let mut renderer = Renderer::new(decode(&recording).unwrap(), 48_000).unwrap();
    renderer.sync(0.25, false, 1.0, 0.0, 0.8);
    assert_eq!(renderer.position(), 0.25);

    renderer.sync(0.0, false, f64::NAN, 0.0, 0.8);

    assert_eq!(renderer.position(), 0.25);
}

#[test]
fn waveform_distinguishes_sparse_attacks_from_sustained_sound_at_the_same_peak() {
    let folder = tempdir().unwrap();
    let recording = folder.path().join("attacks.wav");
    let format = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&recording, format).unwrap();
    for frame in 0..48_000 {
        let sparse = frame < 24_000 && frame % 10 != 0;
        let sample = if sparse { 0 } else { 16_000 };
        writer.write_sample(sample as i16).unwrap();
    }
    writer.finalize().unwrap();

    let decoded = decode(&recording).unwrap();
    let sparse_attack = decoded.peaks[100];
    let sustained = decoded.peaks[1400];
    assert!(sparse_attack < 0.5);
    assert_eq!(sustained, 1.0);
}
