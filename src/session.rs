use crate::{
    playlist::{Playlist, Track},
    transport::Transport,
    view::{Action, visible_tracks},
};

pub struct Session {
    pub playlist: Playlist,
    pub transport: Transport,
    query: String,
}

impl Session {
    pub fn new(playlist: Playlist) -> Self {
        let mut session = Self {
            playlist,
            transport: Transport::default(),
            query: String::new(),
        };
        if let Some(index) = session.playlist.selected {
            session.select(index, false);
        }
        session
    }

    pub fn add(&mut self, tracks: Vec<Track>) {
        let was_empty = self.playlist.tracks.is_empty();
        self.playlist.add(tracks);
        if was_empty {
            self.select(0, false);
        }
    }

    pub fn current(&self) -> Option<&Track> {
        let index = self.playlist.selected?;
        self.playlist.tracks.get(index)
    }

    pub fn show(&self, state: &mut crate::view::State) {
        state.tracks.clone_from(&self.playlist.tracks);
        state.collections.clone_from(&self.playlist.collections);
        state.active_collection = self.playlist.active_collection;
        state.selected = self.playlist.selected;
        state.playing = self.transport.playing;
        state.position = self.transport.position;
        state.start = self.transport.start;
        state.duration = self.transport.duration;
        let current = self.current();
        state.speed = current.map_or(1.0, |track| track.speed);
        state.semitones = current.map_or(0, |track| track.semitones);
        state.cents = current.map_or(0, |track| track.cents);
    }

    fn select(&mut self, index: usize, autoplay: bool) {
        let Some(track) = self.playlist.tracks.get(index) else {
            return;
        };
        self.playlist.selected = Some(index);
        self.transport = Transport::new(track.duration, track.start);
        if autoplay {
            self.transport.toggle();
        }
    }

    pub fn apply(&mut self, action: Action) -> anyhow::Result<()> {
        match action {
            Action::Search(query) => self.query = query,
            Action::CreateCollection(name, tracks) => {
                self.playlist.create_collection(&name, &tracks)?
            }
            Action::RenameCollection(index, name) => {
                self.playlist.rename_collection(index, &name)?
            }
            Action::MoveCollection(from, to) => self.playlist.move_collection(from, to),
            Action::DeleteCollection(index) => self.playlist.delete_collection(index),
            Action::SetMembership(collection, tracks, included) => {
                self.playlist.set_membership(collection, &tracks, included);
            }
            Action::SwitchCollection(collection) => {
                if collection.is_none_or(|index| index < self.playlist.collections.len()) {
                    self.playlist.active_collection = collection;
                }
            }
            action => self.apply_to_track(action),
        }
        Ok(())
    }

    fn navigate(&mut self, current: usize, direction: Action) {
        let mut visible = visible_tracks(
            &self.playlist.tracks,
            &self.playlist.collections,
            self.playlist.active_collection,
            &self.query,
        );
        if direction == Action::Previous {
            visible.reverse();
        }
        let position = visible.iter().position(|&index| index == current);
        let next_position = position.map_or(0, |position| position + 1);
        if let Some(&index) = visible.get(next_position) {
            self.select(index, false);
        }
    }

    fn remove_tracks(&mut self, mut tracks: Vec<usize>, current: usize) {
        let removing_current = tracks.contains(&current);
        tracks.sort_unstable();
        tracks.dedup();
        for index in tracks.into_iter().rev() {
            self.playlist.remove(index);
        }
        if !removing_current {
            return;
        }
        if let Some(next) = self.playlist.selected {
            self.select(next, false);
        } else {
            self.transport = Transport::default();
        }
    }

    fn apply_to_track(&mut self, action: Action) {
        let Some(index) = self.playlist.selected else {
            return;
        };
        let Some(track) = self.playlist.tracks.get_mut(index) else {
            return;
        };
        match action {
            Action::Toggle => self.transport.toggle(),
            Action::Select(index, autoplay) => self.select(index, autoplay),
            Action::Next | Action::Previous => self.navigate(index, action),
            Action::Move(from, to) if self.query.is_empty() => self.playlist.move_track(from, to),
            Action::Remove(removed) => self.remove_tracks(vec![removed], index),
            Action::RemoveTracks(tracks) => self.remove_tracks(tracks, index),
            Action::Seek(seconds) => {
                self.transport.seek(seconds);
                track.start = self.transport.start;
            }
            Action::Speed(speed) => track.speed = speed.clamp(0.25, 1.5),
            Action::Transpose(semitones) => track.semitones = semitones.clamp(-12, 12),
            Action::FineTune(cents) => track.cents = cents.clamp(-50, 50),
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{playlist::Track, view::Action};

    fn track(name: &str, start: f64) -> Track {
        Track {
            path: name.into(),
            duration: 180.0,
            start,
            speed: 1.0,
            semitones: 0,
            cents: 0,
        }
    }

    #[test]
    fn selecting_a_track_cues_its_saved_start_and_autoplay_starts_playback() {
        let intro = track("intro.mp3", 10.0);
        let solo = track("solo.m4a", 90.0);
        let playlist = Playlist {
            tracks: vec![intro, solo],
            selected: Some(0),
            ..Default::default()
        };
        let mut session = Session::new(playlist);
        session.apply(Action::Toggle).unwrap();
        assert!(session.transport.playing);

        session.apply(Action::Select(1, false)).unwrap();
        assert!(!session.transport.playing);
        assert_eq!(session.transport.position, 90.0);

        session.apply(Action::Select(1, true)).unwrap();
        assert!(session.transport.playing);
        assert_eq!(session.transport.position, 90.0);
    }

    #[test]
    fn returning_to_a_track_restores_its_saved_start_speed_and_tuning() {
        let solo = track("solo.m4a", 0.0);
        let rhythm = track("rhythm.wav", 30.0);
        let playlist = Playlist {
            tracks: vec![solo, rhythm],
            selected: Some(0),
            ..Default::default()
        };
        let mut session = Session::new(playlist);
        session.apply(Action::Seek(92.25)).unwrap();
        session.apply(Action::Speed(0.5)).unwrap();
        session.apply(Action::Transpose(-1)).unwrap();
        session.apply(Action::FineTune(12)).unwrap();

        session.apply(Action::Next).unwrap();
        let next = session.playlist.selected.unwrap();
        assert_eq!(next, 1);
        assert_eq!(session.transport.position, 30.0);
        assert_eq!(session.playlist.tracks[next].speed, 1.0);

        session.apply(Action::Previous).unwrap();
        let restored = &session.playlist.tracks[session.playlist.selected.unwrap()];
        assert_eq!(session.transport.position, 92.25);
        assert_eq!(restored.speed, 0.5);
        assert_eq!(restored.semitones, -1);
        assert_eq!(restored.cents, 12);
    }

    #[test]
    fn next_and_previous_follow_filtered_collection_order_without_wrapping() -> anyhow::Result<()> {
        let outside = track("solo outside.mp3", 1.0);
        let outro = track("Solo outro.mp3", 21.0);
        let rhythm = track("rhythm.mp3", 31.0);
        let intro = track("Solo intro.mp3", 41.0);
        let mut session = Session::new(Playlist::default());
        session.add(vec![outside, outro, rhythm, intro]);
        let practice = 0;
        session.apply(Action::CreateCollection("Practice".into(), vec![3, 2, 1]))?;
        session.apply(Action::Toggle)?;
        session.transport.update(9.0, false);
        session.apply(Action::SwitchCollection(Some(practice)))?;
        session.apply(Action::Search("solo".into()))?;
        assert!(session.transport.playing);
        assert_eq!(session.transport.position, 9.0);
        assert_eq!(session.playlist.selected, Some(0));

        session.apply(Action::Next)?;
        assert_eq!(session.transport.position, 41.0);
        assert!(!session.transport.playing);
        session.apply(Action::Next)?;
        assert_eq!(session.transport.position, 21.0);
        session.apply(Action::Next)?;
        assert_eq!(session.transport.position, 21.0);
        session.apply(Action::Previous)?;
        assert_eq!(session.transport.position, 41.0);
        session.apply(Action::Previous)?;
        assert_eq!(session.transport.position, 41.0);

        session.apply(Action::Select(0, false))?;
        session.apply(Action::Previous)?;
        assert_eq!(session.transport.position, 21.0);
        Ok(())
    }

    #[test]
    fn membership_changes_preserve_playback_and_practice_settings() -> anyhow::Result<()> {
        let song = track("solo.mp3", 10.0);
        let mut session = Session::new(Playlist::default());
        session.add(vec![song]);
        let practice = 0;
        let gig = 1;
        session.apply(Action::CreateCollection("Practice".into(), vec![0]))?;
        session.apply(Action::CreateCollection("Gig".into(), vec![]))?;
        session.apply(Action::SwitchCollection(Some(practice)))?;
        session.apply(Action::Speed(0.5))?;
        session.apply(Action::Transpose(-2))?;
        session.apply(Action::Toggle)?;
        session.transport.update(19.0, false);
        assert_eq!(session.playlist.collections[practice].tracks, [0]);
        assert!(session.playlist.collections[gig].tracks.is_empty());

        session.apply(Action::SetMembership(gig, vec![0], true))?;
        session.apply(Action::SetMembership(practice, vec![0], false))?;
        session.apply(Action::Next)?;
        assert!(session.playlist.collections[practice].tracks.is_empty());
        assert_eq!(session.playlist.collections[gig].tracks, [0]);
        assert_eq!(session.transport.position, 19.0);
        assert!(session.transport.playing);

        session.apply(Action::SwitchCollection(Some(gig)))?;
        let mut state = crate::view::State::default();
        session.show(&mut state);
        assert_eq!(state.position, 19.0);
        assert!(state.playing);
        assert_eq!(state.speed, 0.5);
        assert_eq!(state.semitones, -2);
        Ok(())
    }

    #[test]
    fn collection_edits_update_active_collection_when_library_is_empty() -> anyhow::Result<()> {
        let mut session = Session::new(Playlist::default());
        let mut state = crate::view::State::default();
        session.apply(Action::CreateCollection("Practice".into(), vec![]))?;
        session.apply(Action::CreateCollection("Gig".into(), vec![]))?;
        session.apply(Action::SwitchCollection(Some(0)))?;
        session.apply(Action::RenameCollection(0, "Solos".into()))?;
        session.apply(Action::MoveCollection(0, 1))?;
        session.show(&mut state);
        assert_eq!(state.active_collection, Some(1));
        assert_eq!(state.collections[1].name, "Solos");

        session.apply(Action::DeleteCollection(1))?;
        session.show(&mut state);
        assert_eq!(state.active_collection, None);
        assert_eq!(state.collections.len(), 1);
        assert_eq!(state.collections[0].name, "Gig");
        Ok(())
    }

    #[test]
    fn removing_from_all_music_stops_playback_only_when_playing_track_is_removed()
    -> anyhow::Result<()> {
        let intro = track("intro.wav", 3.0);
        let solo = track("solo.wav", 23.0);
        let bridge = track("bridge.wav", 33.0);
        let outro = track("outro.wav", 43.0);
        let mut session = Session::new(Playlist::default());
        session.add(vec![intro, solo, bridge, outro]);
        session.apply(Action::Select(1, true))?;
        session.transport.update(28.0, false);
        session.apply(Action::RemoveTracks(vec![0, 2]))?;
        assert!(session.transport.playing);
        assert_eq!(session.transport.position, 28.0);
        assert_eq!(session.playlist.selected, Some(0));

        session.apply(Action::RemoveTracks(vec![0]))?;
        assert!(!session.transport.playing);
        assert_eq!(session.transport.position, 43.0);
        assert_eq!(session.current().unwrap().title(), "outro");
        Ok(())
    }

    #[test]
    fn reordering_tracks_is_blocked_during_search_and_resumes_when_cleared() -> anyhow::Result<()> {
        let intro = track("intro.wav", 0.0);
        let solo = track("solo.wav", 10.0);
        let mut session = Session::new(Playlist::default());
        session.add(vec![intro, solo]);
        session.apply(Action::Search("o".into()))?;
        session.apply(Action::Move(0, 1))?;
        assert_eq!(session.playlist.tracks[0].title(), "intro");

        session.apply(Action::Search(String::new()))?;
        session.apply(Action::Move(0, 1))?;
        assert_eq!(session.playlist.tracks[0].title(), "solo");
        Ok(())
    }

    #[test]
    fn first_import_shows_the_cued_track_paused() {
        let mut session = Session::new(Playlist::default());
        assert!(session.playlist.selected.is_none());
        let lesson = track("lesson.mp4", 24.0);

        session.add(vec![lesson]);
        let mut state = crate::view::State::default();
        session.show(&mut state);

        assert_eq!(state.selected, Some(0));
        assert_eq!(state.position, 24.0);
        assert_eq!(state.start, 24.0);
        assert_eq!(state.duration, 180.0);
        assert_eq!(state.speed, 1.0);
        assert!(!state.playing);
    }

    #[test]
    fn moving_a_playing_track_keeps_its_playhead() {
        let solo = track("solo.m4a", 12.0);
        let intro = track("intro.wav", 0.0);
        let mut session = Session::new(Playlist {
            tracks: vec![solo, intro],
            selected: Some(0),
            ..Default::default()
        });
        session.apply(Action::Toggle).unwrap();
        session.transport.update(34.5, false);

        session.apply(Action::Move(0, 1)).unwrap();

        assert_eq!(session.playlist.selected, Some(1));
        assert!(session.transport.playing);
        assert_eq!(session.transport.position, 34.5);
    }

    #[test]
    fn removing_the_playing_track_cues_the_next_track_paused() {
        let intro = track("intro.wav", 10.0);
        let solo = track("solo.m4a", 45.0);
        let mut session = Session::new(Playlist {
            tracks: vec![intro, solo],
            selected: Some(0),
            ..Default::default()
        });
        session.apply(Action::Toggle).unwrap();
        assert!(session.transport.playing);

        session.apply(Action::Remove(0)).unwrap();
        assert!(!session.transport.playing);
        assert_eq!(session.transport.position, 45.0);

        session.apply(Action::Remove(0)).unwrap();
        assert!(session.current().is_none());
        assert_eq!(session.transport.duration, 0.0);
    }
}
