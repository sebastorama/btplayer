use super::*;
use crate::playlist::validate_collection_name;

pub(super) enum Menu {
    Collections,
    Tracks {
        tracks: Vec<usize>,
        y: f32,
    },
    ManageCollection(usize),
    CollectionName {
        editing: Option<usize>,
        tracks: Vec<usize>,
        text: String,
        error: Option<String>,
    },
    ConfirmTrackRemoval(Vec<usize>),
    ConfirmCollectionDelete(usize),
}

impl PlayerView {
    pub(super) fn visible_tracks(&self) -> Vec<usize> {
        crate::view::visible_tracks(
            &self.state.tracks,
            &self.state.collections,
            self.state.active_collection,
            &self.query,
        )
    }

    pub(super) fn show_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.sidebar_open = true;
        self.searching = false;
        self.collection_scroll = gpui::ScrollHandle::new();
        self.collection_cursor = None;
        if matches!(menu, Menu::Collections) {
            self.collection_cursor = self.state.active_collection;
            if let Some(index) = self.collection_cursor {
                self.collection_scroll.scroll_to_item(index);
            }
        }
        self.menu = Some(menu);
        cx.notify();
    }

    pub(super) fn move_selection(&mut self, direction: Direction, cx: &mut Context<Self>) {
        let collection_count = self.state.collections.len();
        match self.menu {
            None => {
                let visible = self.visible_tracks();
                let Some(row) = self
                    .selection
                    .move_row(&visible, self.state.selected, direction)
                else {
                    return;
                };
                self.searching = false;
                self.scroll
                    .scroll_to_item(row, gpui::ScrollStrategy::Nearest);
                cx.notify();
                return;
            }
            Some(Menu::Collections) => {
                // None represents AllMusic, pinned above the first collection.
                self.collection_cursor = match direction {
                    Direction::Up => self
                        .collection_cursor
                        .and_then(|index| index.checked_sub(1)),
                    Direction::Down => direction.next_row(self.collection_cursor, collection_count),
                };
            }
            Some(Menu::Tracks { .. }) => {
                self.collection_cursor =
                    direction.next_row(self.collection_cursor, collection_count);
            }
            _ => return,
        }
        if let Some(index) = self.collection_cursor {
            self.collection_scroll.scroll_to_item(index);
        }
        cx.notify();
    }

    pub(super) fn activate_selection(&mut self, cx: &mut Context<Self>) {
        match &self.menu {
            None => {
                let selected = self
                    .selection
                    .selected(&self.visible_tracks(), self.state.selected);
                if let [index] = selected.as_slice() {
                    self.selection = Selection::default();
                    self.dispatch(Action::Select(*index, true));
                    cx.notify();
                }
            }
            Some(Menu::Collections) => self.switch_collection(self.collection_cursor, cx),
            Some(Menu::Tracks { tracks, .. }) => {
                if let Some(index) = self.collection_cursor {
                    self.toggle_membership(index, tracks);
                }
            }
            _ => {}
        }
    }

    pub(super) fn toggle_membership(&self, index: usize, tracks: &[usize]) {
        let Some(collection) = self.state.collections.get(index) else {
            return;
        };
        let status = menus::membership(&collection.tracks, tracks);
        self.dispatch(Action::SetMembership(
            index,
            tracks.to_vec(),
            status.include_on_click(),
        ));
    }

    pub(super) fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
    }

    pub(super) fn switch_collection(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.dispatch(Action::SwitchCollection(index));
        self.query.clear();
        self.search_changed();
        self.close_menu(cx);
    }

    pub(super) fn search_changed(&mut self) {
        self.dispatch(Action::Search(self.query.clone()));
        self.selection = Selection::default();
        self.last_selection = None;
        self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
    }

    pub(super) fn prompt_collection_name(
        &mut self,
        editing: Option<usize>,
        tracks: Vec<usize>,
        cx: &mut Context<Self>,
    ) {
        let text = editing
            .map(|index| self.state.collections[index].name.clone())
            .unwrap_or_default();
        self.show_menu(
            Menu::CollectionName {
                editing,
                tracks,
                text,
                error: None,
            },
            cx,
        );
    }

    pub(super) fn confirm_menu(&mut self, cx: &mut Context<Self>) {
        match self.menu.take() {
            Some(Menu::CollectionName {
                editing,
                tracks,
                text,
                ..
            }) => {
                if let Err(error) =
                    validate_collection_name(&self.state.collections, &text, editing)
                {
                    self.show_menu(
                        Menu::CollectionName {
                            editing,
                            tracks,
                            text,
                            error: Some(error.to_string()),
                        },
                        cx,
                    );
                    return;
                }
                match editing {
                    Some(index) => self.dispatch(Action::RenameCollection(index, text)),
                    None => self.dispatch(Action::CreateCollection(text, tracks)),
                }
            }
            Some(Menu::ConfirmTrackRemoval(tracks)) => {
                self.selection = Selection::default();
                self.dispatch(Action::RemoveTracks(tracks));
            }
            Some(Menu::ConfirmCollectionDelete(index)) => {
                if self.state.active_collection == Some(index) {
                    self.query.clear();
                    self.search_changed();
                }
                self.dispatch(Action::DeleteCollection(index));
            }
            other => self.menu = other,
        }
        cx.notify();
    }

    pub(super) fn remove_tracks(&mut self, tracks: Vec<usize>, cx: &mut Context<Self>) {
        if tracks.is_empty() {
            return;
        }
        if let Some(index) = self.state.active_collection {
            self.dispatch(Action::SetMembership(index, tracks, false));
            self.selection.replace(&[]);
            cx.notify();
        } else {
            self.show_menu(Menu::ConfirmTrackRemoval(tracks), cx);
        }
    }
}
