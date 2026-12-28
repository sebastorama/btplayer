use crate::playlist::{Collection, Track};
use std::path::PathBuf;

#[derive(Default)]
pub struct State {
    pub tracks: Vec<Track>,
    pub collections: Vec<Collection>,
    pub active_collection: Option<usize>,
    pub import_notice: Option<String>,
    pub selected: Option<usize>,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub start: f64,
    pub speed: f64,
    pub semitones: i32,
    pub cents: i32,
    pub volume: f32,
    pub peaks: Vec<f32>,
    pub has_video: bool,
    pub video_open: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Toggle,
    Seek(f64),
    Previous,
    Next,
    Select(usize, bool),
    Remove(usize),
    RemoveTracks(Vec<usize>),
    CreateCollection(String, Vec<usize>),
    RenameCollection(usize, String),
    DeleteCollection(usize),
    MoveCollection(usize, usize),
    SwitchCollection(Option<usize>),
    SetMembership(usize, Vec<usize>, bool),
    Search(String),
    Move(usize, usize),
    Speed(f64),
    Transpose(i32),
    FineTune(i32),
    Volume(f32),
    AddFiles,
    AddFolder,
    Import(Vec<PathBuf>),
    OpenVideo,
    Dismiss,
}

pub fn visible_tracks(
    tracks: &[Track],
    collections: &[Collection],
    active_collection: Option<usize>,
    query: &str,
) -> Vec<usize> {
    let mut indices = match active_collection.and_then(|index| collections.get(index)) {
        Some(collection) => collection.tracks.clone(),
        None => (0..tracks.len()).collect(),
    };
    if !query.is_empty() {
        let query = query.to_lowercase();
        indices.retain(|&index| tracks[index].title().to_lowercase().contains(&query));
    }
    indices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_insensitive_search_preserves_original_playlist_indices() {
        let titles = ["First riff", "Master solo", "Heavy rhythm", "Solo intro"];
        let tracks = titles.map(|title| Track {
            path: title.into(),
            duration: 90.,
            speed: 1.,
            semitones: 0,
            cents: 0,
            start: 0.,
        });
        assert_eq!(visible_tracks(&tracks, &[], None, ""), [0, 1, 2, 3]);
        assert_eq!(visible_tracks(&tracks, &[], None, "SOLO"), [1, 3]);
    }

    #[test]
    fn searching_a_collection_keeps_its_order_and_excludes_other_library_matches() {
        let track = |name: &str| Track {
            path: name.into(),
            duration: 90.,
            speed: 1.,
            semitones: 0,
            cents: 0,
            start: 0.,
        };
        let tracks = [
            track("Solo A.wav"),
            track("Rhythm.wav"),
            track("Solo B.wav"),
            track("Solo C.wav"),
        ];
        let collections = [Collection {
            name: "Practice".into(),
            tracks: vec![2, 1, 0],
        }];
        assert_eq!(
            visible_tracks(&tracks, &collections, None, "solo"),
            [0, 2, 3]
        );
        assert_eq!(
            visible_tracks(&tracks, &collections, Some(0), "SOLO"),
            [2, 0]
        );
    }
}
