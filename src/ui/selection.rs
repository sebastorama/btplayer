use std::collections::HashSet;

#[derive(Default)]
pub struct Selection {
    marked: Option<HashSet<usize>>,
    anchor: Option<usize>,
}

impl Selection {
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
            .filter(|&index| match &self.marked {
                Some(marked) => marked.contains(&index),
                None => Some(index) == current,
            })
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
