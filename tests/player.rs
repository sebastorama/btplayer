#![cfg(feature = "audio")]

use anyhow::Result;
use btplayer::{
    player::Player,
    view::{Action, State},
};
use std::{
    thread,
    time::{Duration, Instant},
};

#[test]
fn importing_a_track_and_reopening_the_player_restores_practice_settings() -> Result<()> {
    let library = tempfile::tempdir()?;
    let path = library.path().join("playlist.json");
    let track = library.path().join("lesson.wav");
    write_silent_wave(&track, 16000)?;

    let mut state = State::default();
    let mut player = Player::open(path.clone(), &mut state)?;
    assert!(state.tracks.is_empty());
    player.dispatch(Action::Import(vec![track]), &mut state);
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.peaks.is_empty() {
        player.tick(&mut state);
        assert!(Instant::now() < deadline, "{:?}", state.message);
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state.duration, 2.0);
    assert_eq!(state.speed, 1.0);
    player.dispatch(Action::Seek(1.25), &mut state);
    player.dispatch(Action::Speed(0.25), &mut state);
    drop(player);

    let mut restored = State::default();
    let _player = Player::open(path, &mut restored)?;
    assert_eq!(restored.start, 1.25);
    assert_eq!(restored.position, 1.25);
    assert_eq!(restored.speed, 0.25);
    assert!(!restored.playing);
    Ok(())
}

#[test]
#[ignore = "requires an output device or ALSA null sink"]
fn playing_while_loading_runs_to_the_end_and_returns_to_saved_start() -> Result<()> {
    let library = tempfile::tempdir()?;
    let track = library.path().join("phrase.wav");
    write_silent_wave(&track, 8000)?;
    let path = library.path().join("playlist.json");
    let mut saved = btplayer::playlist::Playlist::default();
    saved.add(btplayer::playlist::scan(vec![track])?);
    saved.save(&path)?;

    let mut state = State::default();
    let mut player = Player::open(path, &mut state)?;
    player.dispatch(Action::Seek(0.75), &mut state);
    player.dispatch(Action::Toggle, &mut state);
    assert!(state.playing);
    let deadline = Instant::now() + Duration::from_secs(3);
    while state.playing {
        player.tick(&mut state);
        assert!(Instant::now() < deadline, "{:?}", state.message);
        thread::sleep(Duration::from_millis(10));
    }
    assert!(state.message.is_none(), "{:?}", state.message);
    assert_eq!(state.position, 0.75);
    Ok(())
}

fn write_silent_wave(path: &std::path::Path, samples: u32) -> Result<()> {
    let format = hound::WavSpec {
        channels: 1,
        sample_rate: 8000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, format)?;
    for _ in 0..samples {
        writer.write_sample(0_i16)?;
    }
    writer.finalize()?;
    Ok(())
}

#[test]
fn reselecting_a_missing_track_retries_after_the_file_returns() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("playlist.json");
    let track = folder.path().join("offline.wav");
    write_silent_wave(&track, 8000)?;
    let mut saved = btplayer::playlist::Playlist::default();
    saved.add(btplayer::playlist::scan(vec![track.clone()])?);
    saved.save(&path)?;
    std::fs::remove_file(&track)?;

    let mut state = State::default();
    let mut player = Player::open(path, &mut state)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    while !state
        .message
        .as_deref()
        .is_some_and(|message| message.contains("Cannot decode"))
    {
        player.tick(&mut state);
        assert!(Instant::now() < deadline, "{:?}", state.message);
        thread::sleep(Duration::from_millis(10));
    }
    assert!(state.peaks.is_empty());
    assert!(!state.playing);

    write_silent_wave(&track, 8000)?;
    player.dispatch(Action::Select(0, false), &mut state);
    while state.peaks.is_empty() {
        player.tick(&mut state);
        assert!(Instant::now() < deadline, "{:?}", state.message);
        thread::sleep(Duration::from_millis(10));
    }
    assert!(state.message.is_none());
    Ok(())
}

fn wait_for_first_track(player: &mut Player, state: &mut State) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while state.tracks.is_empty() {
        player.tick(state);
        assert!(Instant::now() < deadline, "{:?}", state.message);
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn all_music_import_notice_counts_only_new_tracks_and_clears_on_dismiss() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let library = folder.path().join("playlist.json");
    let song = folder.path().join("phrase.wav");
    write_silent_wave(&song, 8000)?;
    let mut state = State::default();
    let mut player = Player::open(library, &mut state)?;
    assert!(state.import_notice.is_none());

    player.dispatch(Action::Import(vec![song.clone(), song]), &mut state);
    wait_for_first_track(&mut player, &mut state);

    assert_eq!(
        state.import_notice.as_deref(),
        Some("1 track added to AllMusic")
    );
    player.dispatch(Action::Dismiss, &mut state);
    assert!(state.import_notice.is_none());
    Ok(())
}

#[test]
fn imports_add_to_all_music_without_changing_the_active_collection() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let library = folder.path().join("playlist.json");
    let song = folder.path().join("lesson.wav");
    write_silent_wave(&song, 8000)?;
    let mut state = State::default();
    let mut player = Player::open(library.clone(), &mut state)?;
    let practice = 0;
    player.dispatch(
        Action::CreateCollection("Practice".into(), vec![]),
        &mut state,
    );
    assert_eq!(state.active_collection, None);
    player.dispatch(Action::SwitchCollection(Some(practice)), &mut state);
    assert_eq!(state.active_collection, Some(practice));

    player.dispatch(Action::Import(vec![song]), &mut state);
    wait_for_first_track(&mut player, &mut state);
    assert_eq!(state.active_collection, Some(practice));
    assert!(state.collections[practice].tracks.is_empty());
    drop(player);

    let mut restored = State::default();
    let _player = Player::open(library, &mut restored)?;
    assert_eq!(restored.active_collection, Some(practice));
    assert_eq!(restored.collections[practice].name, "Practice");
    assert!(restored.collections[practice].tracks.is_empty());
    assert_eq!(restored.tracks[0].title(), "lesson");
    Ok(())
}
