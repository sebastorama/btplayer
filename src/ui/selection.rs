use std::collections::HashSet;

#[derive(Clone, Copy)]
pub(super) enum Direction {
    Up,
    Down,
}

impl Direction {
    pub(super) fn next_row(self, row: Option<usize>, count: usize) -> Option<usize> {
        let last = count.checked_sub(1)?;
        let next = match (self, row) {
            (Self::Up, None) => last,
            (Self::Down, None) => 0,
            (Self::Up, Some(row)) => row.saturating_sub(1),
            (Self::Down, Some(row)) => row + 1,
        };
        Some(next.min(last))
    }
}

#[derive(Default)]
pub struct Selection {
    marked: Option<HashSet<usize>>,
    anchor: Option<usize>,
}

impl Selection {
    fn contains(&self, track: usize, current: Option<usize>) -> bool {
        match &self.marked {
            Some(marked) => marked.contains(&track),
            None => Some(track) == current,
        }
    }

    pub(super) fn move_row(
        &mut self,
        visible: &[usize],
        current: Option<usize>,
        direction: Direction,
    ) -> Option<usize> {
        let is_selected = |&track: &usize| self.contains(track, current);
        let row = match direction {
            Direction::Up => visible.iter().position(is_selected),
            Direction::Down => visible.iter().rposition(is_selected),
        };
        let next = direction.next_row(row, visible.len())?;
        self.replace(&[visible[next]]);
        Some(next)
    }

    pub fn replace(&mut self, tracks: &[usize]) {
        self.marked = Some(tracks.iter().copied().collect());
        self.anchor = tracks.first().copied();
    }

    pub fn toggle(&mut self, current: Option<usize>, target: usize) {
        let marked = self
            .marked
            .get_or_insert_with(|| current.into_iter().collect());
        if !marked.insert(target) {
            marked.remove(&target);
        }
        self.anchor = Some(target);
    }

    pub fn selected(&self, visible: &[usize], current: Option<usize>) -> Vec<usize> {
        visible
            .iter()
            .copied()
            .filter(|&index| self.contains(index, current))
            .collect()
    }

    pub fn extend(&mut self, visible: &[usize], current: Option<usize>, target: usize) {
        let Some(end) = visible.iter().position(|&index| index == target) else {
            return;
        };
        let anchor = self.anchor.or(current);
        let start = visible
            .iter()
            .position(|&index| Some(index) == anchor)
            .unwrap_or(end);
        self.anchor = Some(visible[start]);
        let range = &visible[start.min(end)..=start.max(end)];
        self.marked = Some(range.iter().copied().collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_follow_visible_order_and_stop_at_the_first_and_last_tracks() {
        let current = Some(4);
        let visible = [4, 1, 3];
        let mut selection = Selection::default();
        assert_eq!(
            selection.move_row(&visible, current, Direction::Up),
            Some(0)
        );
        assert_eq!(
            selection.move_row(&visible, current, Direction::Down),
            Some(1)
        );
        assert_eq!(selection.selected(&visible, current), [1]);
        selection.move_row(&visible, current, Direction::Down);
        assert_eq!(
            selection.move_row(&visible, current, Direction::Down),
            Some(2)
        );
        assert_eq!(selection.selected(&visible, current), [3]);
    }

    #[test]
    fn arrows_enter_filtered_results_from_either_end_when_the_loaded_track_is_hidden() {
        let current = Some(2);
        let visible = [5, 0];
        let mut selection = Selection::default();
        assert!(selection.selected(&visible, current).is_empty());
        assert_eq!(selection.move_row(&[], current, Direction::Up), None);
        selection.move_row(&visible, current, Direction::Up);
        assert_eq!(selection.selected(&visible, current), [0]);
        selection.replace(&[]);
        selection.move_row(&visible, current, Direction::Down);
        assert_eq!(selection.selected(&visible, current), [5]);
    }

    #[test]
    fn arrows_collapse_a_multiselection_to_the_adjacent_track_in_visible_order() {
        let visible = [7, 5, 1, 4];
        let current = Some(7);
        let marked = [1, 5];
        let mut selection = Selection::default();
        selection.replace(&marked);
        assert_eq!(selection.selected(&visible, current), [5, 1]);
        selection.move_row(&visible, current, Direction::Down);
        assert_eq!(selection.selected(&visible, current), [4]);
        selection.replace(&marked);
        selection.move_row(&visible, current, Direction::Up);
        assert_eq!(selection.selected(&visible, current), [7]);
    }

    #[test]
    fn select_all_is_limited_to_search_results_and_clear_deselects_the_loaded_track() {
        let current = Some(2);
        let visible = [2, 0];
        let mut selection = Selection::default();
        selection.replace(&visible);
        assert_eq!(selection.selected(&[0, 1, 2], current), [0, 2]);
        selection.replace(&[]);
        assert!(selection.selected(&visible, current).is_empty());
    }

    #[test]
    fn toggling_preserves_visible_order_and_can_leave_nothing_selected() {
        let visible = [2, 0, 1];
        let current = Some(1);
        let mut selection = Selection::default();
        selection.toggle(current, 2);
        assert_eq!(selection.selected(&visible, current), [2, 1]);
        selection.toggle(current, 1);
        assert_eq!(selection.selected(&visible, current), [2]);
        selection.toggle(current, 2);
        assert!(selection.selected(&visible, current).is_empty());
    }

    #[test]
    fn extending_selection_covers_the_visible_range_in_collection_order() {
        let visible = [4, 1, 3, 0];
        let current = Some(4);
        let mut selection = Selection::default();
        assert_eq!(selection.selected(&visible, current), [4]);
        selection.extend(&visible, current, 3);
        assert_eq!(selection.selected(&visible, current), [4, 1, 3]);
    }
}
