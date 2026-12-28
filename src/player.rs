use crate::{
    audio::{self, Audio, Decoded},
    playlist::{self, Playlist, Track},
    session::Session,
    video::{Video, VideoEvent},
    view::{Action, State},
};
use anyhow::Result;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};

enum Loaded {
    Tracks(Result<Vec<Track>>),
    Audio(PathBuf, Result<Decoded>),
    Video(PathBuf, Result<Video>),
}

pub struct Player {
    session: Session,
    playlist_path: PathBuf,
    save_at: Option<Instant>,
    import_notice_until: Option<Instant>,
    send: Sender<Loaded>,
    results: Receiver<Loaded>,
    decode: Sender<PathBuf>,
    decoded: Option<Decoded>,
    decoding: bool,
    output: Option<Audio>,
    video: Option<Video>,
    opening_video: bool,
}

impl Player {
    pub fn open(path: PathBuf, state: &mut State) -> Result<Self> {
        let session = Session::new(Playlist::load(&path)?);
        let (send, results) = mpsc::channel();
        let (decode, requests) = mpsc::channel::<PathBuf>();
        let completed = send.clone();
        thread::spawn(move || {
            while let Ok(path) = requests.recv() {
                // Skip intermediate selections when browsing through a long playlist.
                let path = requests.try_iter().last().unwrap_or(path);
                let decoded = audio::decode(&path);
                if completed.send(Loaded::Audio(path, decoded)).is_err() {
                    break;
                }
            }
        });
        let mut player = Self {
            session,
            playlist_path: path,
            save_at: None,
            import_notice_until: None,
            send,
            results,
            decode,
            decoded: None,
            decoding: false,
            output: None,
            video: None,
            opening_video: false,
        };
        state.volume = 0.8;
        player.session.show(state);
        player.load(state);
        Ok(player)
    }

    fn load(&mut self, state: &mut State) {
        self.video = None;
        self.opening_video = false;
        state.video_open = false;
        self.output = None;
        self.decoded = None;
        self.decoding = false;
        state.peaks.clear();
        state.has_video = false;
        state.message = None;
        if let Some(track) = self.session.current() {
            state.message = Some("Loading audio…".into());
            self.decoding = self.decode.send(track.path.clone()).is_ok();
        }
    }

    pub fn dispatch(&mut self, action: Action, state: &mut State) {
        if let Action::Import(paths) = action {
            let completed = self.send.clone();
            state.message = Some("Scanning files…".into());
            thread::spawn(move || {
                let _ = completed.send(Loaded::Tracks(playlist::scan(paths)));
            });
            return;
        }
        if let Action::OpenVideo = action {
            self.open_video(state);
            return;
        }
        if let Action::Dismiss = action {
            state.message = None;
            state.import_notice = None;
            self.import_notice_until = None;
            return;
        }
        if let Action::Volume(level) = action {
            state.volume = level.clamp(0.0, 1.0);
            if let Some(output) = &mut self.output {
                output.set_volume(state.volume);
            }
            return;
        }
        let before = self.session.current().map(|track| track.path.clone());
        let sync = matches!(
            action,
            Action::Toggle
                | Action::Select(..)
                | Action::Seek(_)
                | Action::Speed(_)
                | Action::Transpose(_)
                | Action::FineTune(_)
        );
        let persist = !matches!(action, Action::Toggle | Action::Search(_));
        let retry = matches!(action, Action::Select(..) | Action::Toggle);
        if let Err(error) = self.session.apply(action) {
            state.message = Some(error.to_string());
            return;
        }
        self.session.show(state);
        if persist {
            self.schedule_save();
        }
        let after = self.session.current().map(|track| &track.path);
        let unavailable = !self.decoding && self.decoded.is_none() && self.output.is_none();
        let retry_selection = retry && unavailable && after.is_some();
        if before.as_ref() != after || retry_selection {
            self.load(state);
        } else if sync {
            self.sync(state);
        }
    }

    fn sync(&mut self, state: &mut State) {
        if state.playing
            && let Some(decoded) = self.decoded.take()
        {
            match Audio::new(decoded) {
                Ok(output) => self.output = Some(output),
                Err(error) => {
                    self.session.transport.playing = false;
                    state.playing = false;
                    state.message = Some(format!("Audio output: {error:#}"));
                    return;
                }
            }
        }
        if let Some(output) = &mut self.output {
            let fractional = f64::from(state.cents) / 100.0;
            let pitch = f64::from(state.semitones) + fractional;
            output.sync(
                state.position,
                state.playing,
                state.speed,
                pitch,
                state.volume,
            );
        }
        if let Some(video) = self.video.as_mut() {
            video.sync(state.position, state.playing, state.speed);
        }
    }

    fn open_video(&mut self, state: &State) {
        if !state.has_video || self.opening_video || self.video.is_some() {
            return;
        }
        let Some(track) = self.session.current() else {
            return;
        };
        let path = track.path.clone();
        self.opening_video = true;
        let completed = self.send.clone();
        thread::spawn(move || {
            let result = Video::open(&path);
            let _ = completed.send(Loaded::Video(path, result));
        });
    }

    fn schedule_save(&mut self) {
        self.save_at = Some(Instant::now() + Duration::from_millis(250));
    }

    fn receive(&mut self, result: Loaded, state: &mut State) -> Result<()> {
        match result {
            Loaded::Tracks(tracks) => {
                let tracks = tracks?;
                if tracks.is_empty() {
                    state.message = Some("No playable tracks found.".into());
                    return Ok(());
                }
                let first = self.session.current().is_none();
                let previous_count = self.session.playlist.tracks.len();
                self.session.add(tracks);
                self.session.show(state);
                let added = state.tracks.len() - previous_count;
                let noun = if added == 1 { "track" } else { "tracks" };
                state.import_notice = Some(format!("{added} {noun} added to AllMusic"));
                self.schedule_save();
                state.message = None;
                if first {
                    self.load(state);
                }
                self.import_notice_until = Some(Instant::now() + Duration::from_secs(4));
            }
            Loaded::Video(path, result) => {
                if self
                    .session
                    .current()
                    .is_none_or(|track| track.path != path)
                {
                    return Ok(());
                }
                self.opening_video = false;
                let mut video = result?;
                video.sync(state.position, state.playing, state.speed);
                self.video = Some(video);
                state.video_open = true;
            }
            Loaded::Audio(path, result) => {
                if self
                    .session
                    .current()
                    .is_none_or(|track| track.path != path)
                {
                    return Ok(());
                }
                self.decoding = false;
                let mut decoded = result.inspect_err(|_| {
                    self.session.transport.playing = false;
                    state.playing = false;
                })?;
                state.message = None;
                state.duration = decoded.duration;
                self.session.transport.duration = decoded.duration;
                state.has_video = decoded.has_video;
                state.peaks = std::mem::take(&mut decoded.peaks);
                self.decoded = Some(decoded);
                self.open_video(state);
                self.sync(state);
            }
        }
        Ok(())
    }

    pub fn tick(&mut self, state: &mut State) -> bool {
        let mut changed = false;
        if self
            .import_notice_until
            .is_some_and(|until| Instant::now() >= until)
        {
            state.import_notice = None;
            self.import_notice_until = None;
            changed = true;
        }
        while let Ok(result) = self.results.try_recv() {
            changed = true;
            if let Err(error) = self.receive(result, state) {
                state.message = Some(format!("{error:#}"));
            }
        }
        if state.playing
            && let Some(output) = &self.output
        {
            let ended = output.ended();
            self.session.transport.update(output.position(), ended);
            state.position = self.session.transport.position;
            state.playing = self.session.transport.playing;
            changed = true;
            if ended {
                self.sync(state);
            }
        }
        if let Some(video) = self.video.as_mut() {
            let events = video
                .poll(state.position, state.playing, state.speed)
                .unwrap_or_else(|error| {
                    state.message = Some(format!("Video: {error}"));
                    vec![VideoEvent::Closed]
                });
            for event in events {
                changed = true;
                match event {
                    VideoEvent::Closed => {
                        self.video = None;
                        state.video_open = false;
                    }
                    VideoEvent::Toggle => self.dispatch(Action::Toggle, state),
                }
            }
        }
        if self.save_at.is_some_and(|at| Instant::now() >= at) {
            self.save_at = None;
            if let Err(error) = self.session.playlist.save(&self.playlist_path) {
                state.message = Some(format!("Cannot save playlist: {error}"));
                changed = true;
            }
        }
        changed
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if self.save_at.is_some()
            && let Err(error) = self.session.playlist.save(&self.playlist_path)
        {
            eprintln!("Cannot save playlist: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_opens_automatically_and_closes_when_track_is_removed() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let clip = folder.path().join("lesson.mkv");
        let created = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=s=64x64:r=25",
                "-f",
                "lavfi",
                "-i",
                "anullsrc",
                "-t",
                "1",
                "-c:v",
                "ffv1",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&clip)
            .status()?;
        assert!(created.success());
        let mut state = State::default();
        let mut player = Player::open(folder.path().join("session.json"), &mut state)?;
        assert!(!state.video_open);
        player.dispatch(Action::Import(vec![clip]), &mut state);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !state.video_open {
            player.tick(&mut state);
            assert!(Instant::now() < deadline, "{:?}", state.message);
            thread::sleep(Duration::from_millis(10));
        }
        assert!(state.has_video);
        assert!(!state.playing);
        player.dispatch(Action::Remove(0), &mut state);
        assert!(!state.video_open);
        assert!(!state.has_video);
        Ok(())
    }
}
