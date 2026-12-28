use super::{Collection, Playlist};
use anyhow::{Result, ensure};
use std::collections::HashSet;

pub fn validate_collection_name(
    collections: &[Collection],
    name: &str,
    editing: Option<usize>,
) -> Result<()> {
    let normalized = name.trim().to_lowercase();
    ensure!(!normalized.is_empty(), "Enter a collection name.");
    ensure!(normalized != "allmusic", "AllMusic is reserved.");
    for (index, collection) in collections.iter().enumerate() {
        if Some(index) == editing {
            continue;
        }
        ensure!(
            collection.name.to_lowercase() != normalized,
            "This collection already exists."
        );
    }
    Ok(())
}

impl Playlist {
    pub fn create_collection(&mut self, name: &str, tracks: &[usize]) -> Result<()> {
        validate_collection_name(&self.collections, name, None)?;
        let index = self.collections.len();
        self.collections.push(Collection {
            name: name.trim().to_owned(),
            tracks: Vec::new(),
        });
        self.set_membership(index, tracks, true);
        Ok(())
    }

    pub fn set_membership(&mut self, collection: usize, tracks: &[usize], included: bool) {
        let Some(target) = self.collections.get_mut(collection) else {
            return;
        };
        if !included {
            let to_remove: HashSet<_> = tracks.iter().copied().collect();
            target.tracks.retain(|index| !to_remove.contains(index));
            return;
        }
        let mut members: HashSet<_> = target.tracks.iter().copied().collect();
        for &index in tracks {
            if index < self.tracks.len() && members.insert(index) {
                target.tracks.push(index);
            }
        }
    }

    pub fn rename_collection(&mut self, index: usize, name: &str) -> Result<()> {
        ensure!(
            index < self.collections.len(),
            "Collection no longer exists."
        );
        validate_collection_name(&self.collections, name, Some(index))?;
        self.collections[index].name = name.trim().to_owned();
        Ok(())
    }

    pub fn delete_collection(&mut self, index: usize) {
        if index >= self.collections.len() {
            return;
        }
        self.collections.remove(index);
        self.active_collection = match self.active_collection {
            Some(active) if active == index => None,
            Some(active) if active > index => Some(active - 1),
            active => active,
        };
    }

    pub fn move_collection(&mut self, from: usize, to: usize) {
        if from >= self.collections.len() || to >= self.collections.len() {
            return;
        }
        let moved = self.collections.remove(from);
        self.collections.insert(to, moved);
        if let Some(active) = &mut self.active_collection {
            remap_moved_index(active, from, to);
        }
    }
}

pub(super) fn remap_moved_index(index: &mut usize, from: usize, to: usize) {
    if *index == from {
        *index = to;
    } else if from < *index && *index <= to {
        *index -= 1;
    } else if to <= *index && *index < from {
        *index += 1;
    }
}

impl Collection {
    pub(super) fn move_track(&mut self, from_track: usize, to_track: usize) {
        let Some(from_position) = self.tracks.iter().position(|&track| track == from_track) else {
            return;
        };
        let Some(to_position) = self.tracks.iter().position(|&track| track == to_track) else {
            return;
        };
        self.tracks.remove(from_position);
        self.tracks.insert(to_position, from_track);
    }
}
