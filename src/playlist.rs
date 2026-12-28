use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

mod collections;
pub use collections::validate_collection_name;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub path: PathBuf,
    pub duration: f64,
    pub speed: f64,
    pub semitones: i32,
    pub cents: i32,
    pub start: f64,
}

impl Track {
    pub fn title(&self) -> String {
        self.path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Collection {
    pub name: String,
    /// Track indices in AllMusic, in this collection's order.
    pub tracks: Vec<usize>,
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Playlist {
    pub tracks: Vec<Track>,
    pub selected: Option<usize>,
    #[serde(default)]
    pub collections: Vec<Collection>,
    /// None selects AllMusic, which contains every imported track.
    pub active_collection: Option<usize>,
}

impl Playlist {
    pub fn remove(&mut self, index: usize) {
        if index >= self.tracks.len() {
            return;
        }
        self.tracks.remove(index);
        for collection in &mut self.collections {
            collection.tracks.retain_mut(|member| {
                if *member == index {
                    return false;
                }
                if *member > index {
                    *member -= 1;
                }
                true
            });
        }
        if self.tracks.is_empty() {
            self.selected = None;
            return;
        }
        if let Some(selected) = self.selected {
            let removed_before_selection = index < selected;
            let removed_last_selected = selected == self.tracks.len();
            if removed_before_selection || removed_last_selected {
                self.selected = Some(selected - 1);
            }
        }
    }

    pub fn move_track(&mut self, from: usize, to: usize) {
        if from >= self.tracks.len() || to >= self.tracks.len() {
            return;
        }
        if let Some(index) = self.active_collection {
            if let Some(collection) = self.collections.get_mut(index) {
                collection.move_track(from, to);
            }
            return;
        }
        let moved = self.tracks.remove(from);
        self.tracks.insert(to, moved);
        if let Some(index) = &mut self.selected {
            collections::remap_moved_index(index, from, to);
        }
        for collection in &mut self.collections {
            for index in &mut collection.tracks {
                collections::remap_moved_index(index, from, to);
            }
        }
    }

    pub fn load(path: &Path) -> Result<Self> {
        let contents = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut playlist: Self =
            serde_json::from_slice(&contents).context("Cannot read the saved playlist")?;
        for track in &mut playlist.tracks {
            track.speed = track.speed.clamp(0.25, 1.5);
            track.semitones = track.semitones.clamp(-12, 12);
            track.cents = track.cents.clamp(-50, 50);
            track.duration = track.duration.max(0.0);
            track.start = track.start.clamp(0.0, track.duration);
        }
        if playlist.tracks.is_empty() {
            playlist.selected = None;
        } else if playlist
            .selected
            .is_none_or(|index| index >= playlist.tracks.len())
        {
            playlist.selected = Some(0);
        }
        playlist.active_collection = playlist
            .active_collection
            .filter(|&index| index < playlist.collections.len());
        for collection in &mut playlist.collections {
            let mut seen = HashSet::new();
            collection.tracks.retain(|&index| {
                let valid = index < playlist.tracks.len();
                valid && seen.insert(index)
            });
        }
        Ok(playlist)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let folder = path.parent().context("Invalid playlist path")?;
        fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        let contents = serde_json::to_vec_pretty(self)?;
        file.write_all(&contents)?;
        file.persist(path)?;
        Ok(())
    }

    pub fn add(&mut self, tracks: Vec<Track>) {
        let mut paths: HashSet<_> = self.tracks.iter().map(|track| track.path.clone()).collect();
        for track in tracks {
            if paths.insert(track.path.clone()) {
                self.tracks.push(track);
            }
        }
        if self.selected.is_none() && !self.tracks.is_empty() {
            self.selected = Some(0);
        }
    }
}

const MIN_FOLDER_SECONDS: f64 = 15.0;

pub fn scan(paths: Vec<PathBuf>) -> Result<Vec<Track>> {
    let mut tracks = Vec::new();
    for path in paths {
        let root = path.canonicalize()?;
        if root.is_dir() {
            scan_folder(&root, &mut tracks)?;
        } else if root.is_file() {
            import_file(root, 0.0, &mut tracks)?;
        }
    }
    Ok(tracks)
}

fn scan_folder(root: &Path, tracks: &mut Vec<Track>) -> Result<()> {
    let mut entries = fs::read_dir(root)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            scan_folder(&path, tracks)?;
        } else if kind.is_file() {
            import_file(path, MIN_FOLDER_SECONDS, tracks)?;
        }
    }
    Ok(())
}

fn import_file(path: PathBuf, minimum: f64, tracks: &mut Vec<Track>) -> Result<()> {
    let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
        return Ok(());
    };
    let duration = match extension.to_ascii_lowercase().as_str() {
        "wav" | "wave" => match wave_duration(&path) {
            Some(seconds) => Some(seconds),
            None => probe_duration(&path)?,
        },
        "mp3" | "aif" | "aiff" | "m4a" | "opus" | "wma" | "flac" | "ogg" | "aac" | "webm"
        | "mkv" | "mp4" | "mov" | "m4v" | "avi" | "wmv" => probe_duration(&path)?,
        _ => None,
    };
    let Some(duration) = duration else {
        return Ok(());
    };
    if duration < minimum || duration <= 0.0 || !duration.is_finite() {
        return Ok(());
    }
    tracks.push(Track {
        path,
        duration,
        speed: 1.0,
        semitones: 0,
        cents: 0,
        start: 0.0,
    });
    Ok(())
}

fn probe_duration(path: &Path) -> Result<Option<f64>> {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "a:0"])
        .args([
            "-show_entries",
            "format=duration:stream=codec_type",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .context("Could not start ffprobe. Install FFmpeg and check PATH.")?;
    if !output.status.success() {
        return Ok(None);
    }
    let media: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    if media["streams"][0]["codec_type"] != "audio" {
        return Ok(None);
    }
    let duration = media["format"]["duration"]
        .as_str()
        .and_then(|value| value.parse().ok());
    Ok(duration)
}

fn wave_duration(path: &Path) -> Option<f64> {
    let wave = hound::WavReader::open(path).ok()?;
    let rate = wave.spec().sample_rate;
    if rate == 0 {
        return None;
    }
    let seconds = f64::from(wave.duration()) / f64::from(rate);
    Some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_silent_wave(path: &Path, seconds: u32) -> Result<()> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(path, spec)?;
        for _ in 0..seconds * spec.sample_rate {
            writer.write_sample(0_i16)?;
        }
        writer.finalize()?;
        Ok(())
    }

    fn write_silent_video(path: &Path, seconds: u32) -> Result<()> {
        let status = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                &format!("color=size=16x16:rate=1:duration={seconds}"),
            ])
            .args([
                "-f",
                "lavfi",
                "-i",
                &format!("anullsrc=r=8000:cl=mono:d={seconds}"),
                "-c:v",
                "ffv1",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(path)
            .status()?;
        assert!(status.success());
        Ok(())
    }

    fn playlist_with_files(paths: &[&Path]) -> Result<Playlist> {
        for path in paths {
            write_silent_wave(path, 1)?;
        }
        let files = paths.iter().map(|path| path.to_path_buf()).collect();
        let mut playlist = Playlist::default();
        playlist.add(scan(files)?);
        Ok(playlist)
    }

    #[test]
    fn folder_import_accepts_nested_audio_starting_at_fifteen_seconds() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let lessons = guitar.path().join("Lessons");
        fs::create_dir(&lessons)?;
        let short_ir = guitar.path().join("Impulse.wav");
        let lesson = lessons.join("Phrasing.WAV");
        write_silent_wave(&short_ir, 14)?;
        write_silent_wave(&lesson, 15)?;

        let tracks = scan(vec![guitar.path().to_owned()])?;

        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].path, lesson.canonicalize()?);
        assert_eq!(tracks[0].duration, 15.0);
        Ok(())
    }

    #[test]
    fn explicitly_opening_a_short_clip_bypasses_the_folder_filter() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let riff = guitar.path().join("Riff.wav");
        write_silent_wave(&riff, 3)?;
        assert!(scan(vec![guitar.path().to_owned()])?.is_empty());

        let tracks = scan(vec![riff.clone()])?;

        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].path, riff.canonicalize()?);
        assert_eq!(tracks[0].duration, 3.0);
        Ok(())
    }

    #[test]
    fn folder_import_keeps_videos_and_skips_partial_files_and_symlink_cycles() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let video = guitar.path().join("Lesson.mkv");
        let partial = guitar.path().join("Recording.webm.part");
        write_silent_wave(&partial, 30)?;
        std::os::unix::fs::symlink(guitar.path(), guitar.path().join("Back"))?;
        write_silent_video(&video, 16)?;

        let tracks = scan(vec![guitar.path().to_owned()])?;

        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].path, video.canonicalize()?);
        assert_eq!(tracks[0].duration, 16.0);
        Ok(())
    }

    #[test]
    fn overlapping_imports_add_each_track_once_in_first_seen_order() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let solo = guitar.path().join("Solo.wav");
        let chords = guitar.path().join("Chords.wav");
        write_silent_wave(&solo, 17)?;
        write_silent_wave(&chords, 18)?;
        let mut playlist = Playlist::default();
        assert_eq!(playlist.selected, None);

        playlist.add(scan(vec![solo.clone(), guitar.path().to_owned()])?);
        playlist.add(scan(vec![chords.clone()])?);

        assert_eq!(playlist.selected, Some(0));
        assert_eq!(playlist.tracks.len(), 2);
        assert_eq!(playlist.tracks[0].path, solo.canonicalize()?);
        assert_eq!(playlist.tracks[1].path, chords.canonicalize()?);
        Ok(())
    }

    #[test]
    fn new_tracks_show_the_file_stem_and_start_at_normal_speed_in_the_original_key() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let riff = guitar.path().join("Décima.Parte 2.wav");
        write_silent_wave(&riff, 17)?;
        let tracks = scan(vec![riff])?;

        let first = &tracks[0];
        assert_eq!(first.title(), "Décima.Parte 2");
        assert_eq!(first.speed, 1.0);
        assert_eq!(first.semitones, 0);
        assert_eq!(first.cents, 0);
        assert_eq!(first.start, 0.0);
        Ok(())
    }

    #[test]
    fn legacy_playlists_open_in_all_music_with_saved_practice_settings() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let saved = folder.path().join("playlist.json");
        let legacy = r#"{
            "tracks": [{"path":"Solo.wav","duration":100,"speed":0.5,"semitones":-2,"cents":8,"start":12.5}],
            "selected": 0
        }"#;
        fs::write(&saved, legacy)?;

        let playlist = Playlist::load(&saved)?;

        assert!(playlist.collections.is_empty());
        assert_eq!(playlist.active_collection, None);
        assert_eq!(playlist.selected, Some(0));
        assert_eq!(playlist.tracks[0].title(), "Solo");
        assert_eq!(playlist.tracks[0].speed, 0.5);
        assert_eq!(playlist.tracks[0].semitones, -2);
        assert_eq!(playlist.tracks[0].cents, 8);
        assert_eq!(playlist.tracks[0].start, 12.5);
        Ok(())
    }

    #[test]
    fn reopening_restores_active_collection_and_collection_track_order() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let saved = folder.path().join("playlist.json");
        let intro = folder.path().join("Intro.wav");
        let solo = folder.path().join("Solo.wav");
        let mut playlist = playlist_with_files(&[&intro, &solo])?;
        playlist.create_collection("Practice", &[1, 0, 1])?;
        playlist.create_collection("Setlist", &[0, 1])?;
        assert_eq!(playlist.active_collection, None);
        playlist.active_collection = Some(1);
        playlist.save(&saved)?;

        let restored = Playlist::load(&saved)?;

        assert_eq!(restored.active_collection, Some(1));
        assert_eq!(restored.collections[0].name, "Practice");
        assert_eq!(restored.collections[0].tracks, [1, 0]);
        assert_eq!(restored.collections[1].name, "Setlist");
        assert_eq!(restored.collections[1].tracks, [0, 1]);
        assert_eq!(restored.tracks.len(), 2);
        Ok(())
    }

    #[test]
    fn collection_creation_trims_names_and_rejects_blank_reserved_or_duplicate_names() -> Result<()>
    {
        let mut playlist = Playlist::default();
        let reserved = " ALLmusic ";
        let blank = "  ";
        let duplicate = "  sÓLOS  ";
        playlist.create_collection(" Sólos ", &[])?;

        assert!(playlist.create_collection(reserved, &[]).is_err());
        assert!(playlist.create_collection(blank, &[]).is_err());
        assert!(playlist.create_collection(duplicate, &[]).is_err());

        assert_eq!(playlist.collections.len(), 1);
        assert_eq!(playlist.collections[0].name, "Sólos");
        Ok(())
    }

    #[test]
    fn renaming_a_collection_allows_case_changes_and_rejects_existing_names() -> Result<()> {
        let mut playlist = Playlist::default();
        playlist.create_collection("Study", &[])?;
        playlist.create_collection("Setlist", &[])?;

        assert!(playlist.rename_collection(0, "SETLIST").is_err());
        assert_eq!(playlist.collections[0].name, "Study");
        playlist.rename_collection(0, " STUDY ")?;
        assert_eq!(playlist.collections[0].name, "STUDY");
        Ok(())
    }

    #[test]
    fn setting_membership_for_mixed_selection_changes_only_target_collection() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let intro = folder.path().join("Intro.wav");
        let solo = folder.path().join("Solo.wav");
        let coda = folder.path().join("Coda.wav");
        let mut playlist = playlist_with_files(&[&intro, &solo, &coda])?;
        playlist.create_collection("Practice", &[1])?;
        playlist.create_collection("Setlist", &[0, 1])?;
        let selected = [0, 1, 2];
        assert_eq!(playlist.collections[0].tracks, [1]);

        playlist.set_membership(0, &selected, true);
        assert_eq!(playlist.collections[0].tracks, [1, 0, 2]);

        playlist.set_membership(0, &selected, false);
        assert!(playlist.collections[0].tracks.is_empty());
        assert_eq!(playlist.collections[1].tracks, [0, 1]);
        assert_eq!(playlist.tracks.len(), 3);
        Ok(())
    }

    #[test]
    fn moving_collections_preserves_the_active_collection() -> Result<()> {
        let mut playlist = Playlist::default();
        playlist.create_collection("Practice", &[])?;
        playlist.create_collection("Setlist", &[])?;
        playlist.create_collection("Lessons", &[])?;
        playlist.active_collection = Some(1);

        playlist.move_collection(0, 2);
        assert_eq!(playlist.active_collection, Some(0));
        assert_eq!(playlist.collections[0].name, "Setlist");

        playlist.move_collection(0, 1);
        assert_eq!(playlist.active_collection, Some(1));
        assert_eq!(playlist.collections[1].name, "Setlist");

        playlist.move_collection(2, 0);
        assert_eq!(playlist.active_collection, Some(2));
        assert_eq!(playlist.collections[2].name, "Setlist");
        Ok(())
    }

    #[test]
    fn deleting_collections_shifts_or_clears_active_collection_and_keeps_tracks() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let solo = folder.path().join("Solo.wav");
        let mut playlist = playlist_with_files(&[&solo])?;
        playlist.create_collection("Practice", &[0])?;
        playlist.create_collection("Setlist", &[0])?;
        playlist.active_collection = Some(1);

        playlist.delete_collection(0);
        assert_eq!(playlist.active_collection, Some(0));
        assert_eq!(playlist.collections[0].name, "Setlist");

        playlist.delete_collection(0);
        assert_eq!(playlist.active_collection, None);
        assert_eq!(playlist.tracks[0].path, solo.canonicalize()?);
        Ok(())
    }

    #[test]
    fn reordering_a_collection_does_not_change_all_music_or_other_collections() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let intro = folder.path().join("Intro.wav");
        let solo = folder.path().join("Solo.wav");
        let coda = folder.path().join("Coda.wav");
        let mut playlist = playlist_with_files(&[&intro, &solo, &coda])?;
        playlist.create_collection("Practice", &[2, 0])?;
        playlist.create_collection("Setlist", &[2, 0, 1])?;
        playlist.active_collection = Some(0);

        playlist.move_track(2, 0);

        assert_eq!(playlist.collections[0].tracks, [0, 2]);
        assert_eq!(playlist.collections[1].tracks, [2, 0, 1]);
        assert_eq!(playlist.tracks[0].path, intro.canonicalize()?);
        assert_eq!(playlist.selected, Some(0));
        Ok(())
    }

    #[test]
    fn moving_tracks_in_all_music_preserves_collection_track_order() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let intro = folder.path().join("Intro.wav");
        let solo = folder.path().join("Solo.wav");
        let coda = folder.path().join("Coda.wav");
        let mut playlist = playlist_with_files(&[&intro, &solo, &coda])?;
        playlist.create_collection("Practice", &[1, 0])?;
        playlist.create_collection("Setlist", &[2, 0, 1])?;

        playlist.move_track(0, 2);
        assert_eq!(playlist.collections[0].tracks, [0, 2]);
        assert_eq!(playlist.collections[1].tracks, [1, 2, 0]);

        playlist.move_track(2, 0);
        assert_eq!(playlist.collections[0].tracks, [1, 0]);
        assert_eq!(playlist.collections[1].tracks, [2, 0, 1]);
        Ok(())
    }

    #[test]
    fn removing_a_track_from_all_music_removes_it_from_every_collection() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let intro = folder.path().join("Intro.wav");
        let solo = folder.path().join("Solo.wav");
        let coda = folder.path().join("Coda.wav");
        let mut playlist = playlist_with_files(&[&intro, &solo, &coda])?;
        playlist.create_collection("Practice", &[1])?;
        playlist.create_collection("Setlist", &[2, 1, 0])?;

        playlist.remove(1);

        assert!(playlist.collections[0].tracks.is_empty());
        assert_eq!(playlist.collections[1].tracks, [1, 0]);
        assert_eq!(playlist.tracks[1].path, coda.canonicalize()?);
        assert!(solo.exists());
        Ok(())
    }

    #[test]
    fn reopening_ignores_stale_or_duplicate_members_and_invalid_active_collection() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let saved = folder.path().join("playlist.json");
        let solo = folder.path().join("Solo.wav");
        let mut playlist = playlist_with_files(&[&solo])?;
        let stale = 99;
        let solo_index = 0;
        playlist.create_collection("Practice", &[solo_index])?;
        playlist.collections[0].tracks.extend([stale, solo_index]);
        playlist.active_collection = Some(stale);
        playlist.save(&saved)?;

        let restored = Playlist::load(&saved)?;

        assert_eq!(restored.active_collection, None);
        assert_eq!(restored.collections[0].tracks, [0]);
        Ok(())
    }

    #[test]
    fn reopening_restores_track_order_selection_and_individual_settings() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let playlist_path = guitar.path().join("settings/playlist.json");
        let solo = guitar.path().join("Solo.wav");
        let backing = guitar.path().join("Backing.wav");
        write_silent_wave(&solo, 30)?;
        write_silent_wave(&backing, 20)?;
        let mut playlist = Playlist::load(&playlist_path)?;
        assert_eq!(playlist.selected, None);
        playlist.add(scan(vec![solo.clone(), backing.clone()])?);
        playlist.save(&playlist_path)?;

        playlist.selected = Some(1);
        let practice = &mut playlist.tracks[1];
        practice.speed = 0.25;
        practice.semitones = -2;
        practice.cents = 14;
        practice.start = 8.25;
        playlist.save(&playlist_path)?;

        let restored = Playlist::load(&playlist_path)?;
        assert_eq!(restored.selected, Some(1));
        assert_eq!(restored.tracks[0].path, solo.canonicalize()?);
        assert_eq!(restored.tracks[0].speed, 1.0);
        let restored_practice = &restored.tracks[1];
        assert_eq!(restored_practice.path, backing.canonicalize()?);
        assert_eq!(restored_practice.speed, 0.25);
        assert_eq!(restored_practice.semitones, -2);
        assert_eq!(restored_practice.cents, 14);
        assert_eq!(restored_practice.start, 8.25);
        Ok(())
    }

    #[test]
    fn reordering_keeps_the_same_track_selected_when_it_moves_or_another_passes_it() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let intro = guitar.path().join("Intro.wav");
        let solo = guitar.path().join("Solo.wav");
        let coda = guitar.path().join("Coda.wav");
        let mut playlist = playlist_with_files(&[&intro, &solo, &coda])?;
        playlist.selected = Some(1);
        assert_eq!(playlist.tracks[1].path, solo.canonicalize()?);

        playlist.move_track(0, 2);

        assert_eq!(playlist.selected, Some(0));
        assert_eq!(playlist.tracks[0].path, solo.canonicalize()?);
        assert_eq!(playlist.tracks[2].path, intro.canonicalize()?);

        playlist.move_track(0, 1);

        assert_eq!(playlist.selected, Some(1));
        assert_eq!(playlist.tracks[0].path, coda.canonicalize()?);
        assert_eq!(playlist.tracks[1].path, solo.canonicalize()?);
        Ok(())
    }

    #[test]
    fn removing_tracks_preserves_files_and_keeps_the_nearest_available_selection() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let intro = guitar.path().join("Intro.wav");
        let solo = guitar.path().join("Solo.wav");
        let coda = guitar.path().join("Coda.wav");
        let mut playlist = playlist_with_files(&[&intro, &solo, &coda])?;
        playlist.selected = Some(1);

        playlist.remove(0);
        assert_eq!(playlist.selected, Some(0));
        assert_eq!(playlist.tracks[0].path, solo.canonicalize()?);
        assert!(intro.exists());

        playlist.remove(0);
        assert_eq!(playlist.selected, Some(0));
        assert_eq!(playlist.tracks[0].path, coda.canonicalize()?);
        assert!(solo.exists());

        playlist.remove(0);
        assert_eq!(playlist.selected, None);
        assert!(playlist.tracks.is_empty());
        assert!(coda.exists());
        Ok(())
    }

    #[test]
    fn loading_an_out_of_bounds_selection_falls_back_to_the_first_track() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let saved = guitar.path().join("playlist.json");
        let solo = guitar.path().join("Solo.wav");
        let mut playlist = playlist_with_files(&[&solo])?;
        playlist.selected = Some(99);
        playlist.save(&saved)?;

        let restored = Playlist::load(&saved)?;

        assert_eq!(restored.selected, Some(0));
        assert_eq!(restored.tracks[0].path, solo.canonicalize()?);
        Ok(())
    }

    #[test]
    fn loading_clamps_out_of_range_track_settings() -> Result<()> {
        let guitar = tempfile::tempdir()?;
        let saved = guitar.path().join("playlist.json");
        let solo = guitar.path().join("Solo.wav");
        write_silent_wave(&solo, 18)?;
        let mut playlist = Playlist::default();
        playlist.add(scan(vec![solo])?);
        let practice = &mut playlist.tracks[0];
        practice.speed = 0.0;
        practice.semitones = 100;
        practice.cents = -800;
        practice.start = -1.0;
        playlist.save(&saved)?;

        let restored = Playlist::load(&saved)?;

        let restored_track = &restored.tracks[0];
        assert_eq!(restored_track.speed, 0.25);
        assert_eq!(restored_track.semitones, 12);
        assert_eq!(restored_track.cents, -50);
        assert_eq!(restored_track.start, 0.0);
        Ok(())
    }
}
