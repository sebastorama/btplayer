use super::*;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Membership {
    None,
    Mixed,
    All,
}

impl Membership {
    pub fn include_on_click(self) -> bool {
        self != Membership::All
    }
}

pub fn membership(members: &[usize], selection: &[usize]) -> Membership {
    let members: HashSet<_> = members.iter().copied().collect();
    let included = selection
        .iter()
        .filter(|track| members.contains(track))
        .count();
    match included {
        0 => Membership::None,
        count if count == selection.len() => Membership::All,
        _ => Membership::Mixed,
    }
}

const ROW_HEIGHT: f32 = 34.;
const HEADER_HEIGHT: f32 = 30.;
const MENU_TOP: f32 = 54.;
const MENU_INSET: f32 = 8.;
const WINDOW_MARGIN: f32 = 10.;
const DANGER: u32 = 0xf7768e;

#[derive(Clone)]
struct CollectionDrag {
    index: usize,
    name: String,
}

impl Render for CollectionDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        bold(self.name.clone(), 15., CYAN)
            .font_family(DISPLAY_FONT)
            .max_w(px(260.))
            .truncate()
            .bg(rgb(EDGE))
            .p(px(8.))
            .rounded(px(6.))
    }
}

fn menu_row() -> Div {
    row()
        .h(px(ROW_HEIGHT))
        .flex_none()
        .gap(px(10.))
        .px(px(10.))
        .rounded(px(5.))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(0x343b58)))
}

fn collection_row(name: &str, count: usize, active: bool, highlighted: bool) -> Div {
    let color = if active { CYAN } else { TEXT };
    menu_row()
        .when(highlighted, |row| row.bg(rgb(0x283457)))
        .child(bold(name, 15., color).flex_1().min_w_0().truncate())
        .child(label(count.to_string(), 13., SECONDARY))
}

fn checkbox(status: Membership) -> Div {
    let outline = if status == Membership::None {
        DIM
    } else {
        CYAN
    };
    let square = row()
        .flex_none()
        .justify_center()
        .size(px(16.))
        .rounded(px(3.))
        .bg(rgb(LCD))
        .border_1()
        .border_color(rgb(outline));
    match status {
        Membership::None => square,
        Membership::Mixed => square.child(div().w(px(10.)).h(px(2.)).bg(rgb(CYAN))),
        Membership::All => square.child(bold("✓", 14., CYAN)),
    }
}

impl PlayerView {
    fn collection_picker(&self, list_height: f32, cx: &Context<Self>) -> Div {
        let all_music = collection_row(
            "AllMusic",
            self.state.tracks.len(),
            self.state.active_collection.is_none(),
            self.collection_cursor.is_none(),
        )
        .id("all-music")
        .on_click(cx.listener(|this, _, _, cx| this.switch_collection(None, cx)));
        let mut list = column()
            .id("collections")
            .track_scroll(&self.collection_scroll)
            .h(px(list_height))
            .overflow_y_scroll();
        for (index, collection) in self.state.collections.iter().enumerate() {
            let active = self.state.active_collection == Some(index);
            let drag = CollectionDrag {
                index,
                name: collection.name.clone(),
            };
            let highlighted = self.collection_cursor == Some(index);
            let item = collection_row(
                &collection.name,
                collection.tracks.len(),
                active,
                highlighted,
            )
            .id(("collection", index))
            .on_click(cx.listener(move |this, _, _, cx| this.switch_collection(Some(index), cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    this.show_menu(Menu::ManageCollection(index), cx);
                }),
            )
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .drag_over::<CollectionDrag>(|style, _, _, _| style.bg(rgb(0x414868)))
            .on_drop(cx.listener(move |this, drag: &CollectionDrag, _, _| {
                if drag.index != index {
                    this.dispatch(Action::MoveCollection(drag.index, index));
                }
            }))
            .drag_over::<TrackDrag>(|style, _, _, _| style.bg(rgb(0x365469)))
            .on_drop(cx.listener(move |this, drag: &TrackDrag, _, cx| {
                this.dispatch(Action::SetMembership(index, drag.tracks.to_vec(), true));
                this.close_menu(cx);
            }));
            list = list.child(item);
        }
        column()
            .child(all_music)
            .child(list)
            .child(self.new_collection_row(Vec::new(), cx))
    }

    fn new_collection_row(&self, tracks: Vec<usize>, cx: &Context<Self>) -> impl IntoElement {
        menu_row()
            .id("new-collection")
            .border_t_1()
            .border_color(rgb(EDGE))
            .child(bold("+ New Collection", 14., CYAN))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.prompt_collection_name(None, tracks.clone(), cx);
            }))
    }

    fn track_menu(&self, tracks: &[usize], list_height: f32, cx: &Context<Self>) -> Div {
        let selection = Rc::new(tracks.to_vec());
        let mut list = column()
            .id("memberships")
            .track_scroll(&self.collection_scroll)
            .h(px(list_height))
            .overflow_y_scroll();
        for (index, collection) in self.state.collections.iter().enumerate() {
            let status = membership(&collection.tracks, tracks);
            let selected = Rc::clone(&selection);
            let item = menu_row()
                .id(("membership", index))
                .when(self.collection_cursor == Some(index), |row| {
                    row.bg(rgb(0x283457))
                })
                .child(checkbox(status))
                .child(
                    label(&collection.name, 15., TEXT)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .on_click(cx.listener(move |this, _, _, _| {
                    this.toggle_membership(index, &selected);
                }));
            list = list.child(item);
        }
        let header = row()
            .h(px(HEADER_HEIGHT))
            .px(px(10.))
            .justify_between()
            .child(bold("COLLECTIONS", 13., SECONDARY))
            .child(label(format!("{} selected", tracks.len()), 13., DIM));
        let remove = menu_row()
            .id("remove-from-library")
            .child(label("Remove from Library", 14., DANGER))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.show_menu(Menu::ConfirmTrackRemoval(selection.to_vec()), cx);
            }));
        column()
            .child(header)
            .child(list)
            .child(self.new_collection_row(tracks.to_vec(), cx))
            .child(remove)
    }

    fn manage_menu(&self, index: usize, cx: &Context<Self>) -> Div {
        let rename = menu_row()
            .id("rename-collection")
            .child(label("Rename", 15., TEXT))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.prompt_collection_name(Some(index), Vec::new(), cx);
            }));
        let delete = menu_row()
            .id("delete-collection")
            .child(label("Delete", 15., DANGER))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.show_menu(Menu::ConfirmCollectionDelete(index), cx);
            }));
        let Some(collection) = self.state.collections.get(index) else {
            return div();
        };
        column()
            .child(bold(&collection.name, 15., CYAN).p(px(10.)).truncate())
            .child(rename)
            .child(delete)
    }

    fn menu_buttons(&self, confirm_label: &'static str, danger: bool, cx: &Context<Self>) -> Div {
        let cancel = key()
            .id("menu-cancel")
            .flex_1()
            .child(label("Cancel", 14., SECONDARY))
            .on_click(cx.listener(|this, _, _, cx| this.close_menu(cx)));
        let accent = if danger { DANGER } else { CYAN };
        let confirm = key()
            .id("menu-confirm")
            .flex_1()
            .bg(rgb(accent))
            .child(bold(confirm_label, 14., LCD))
            .on_click(cx.listener(|this, _, _, cx| this.confirm_menu(cx)));
        row().gap(px(8.)).child(cancel).child(confirm)
    }

    pub(super) fn menu_overlay(&self, sidebar_width: f32, height: f32, cx: &Context<Self>) -> Div {
        let Some(menu) = &self.menu else {
            return div();
        };
        let full_list_height = self.state.collections.len() as f32 * ROW_HEIGHT;
        // Both list menus have two fixed rows plus vertical inset outside the scroll area.
        let fixed_height = 2. * (MENU_INSET + ROW_HEIGHT);
        let max_list_height = height - MENU_TOP - fixed_height - WINDOW_MARGIN;
        let list_height = full_list_height.min(max_list_height.max(0.));
        let mut top = MENU_TOP;
        let mut width = (sidebar_width - 2. * WINDOW_MARGIN).max(280.);
        let content = match menu {
            Menu::Collections => self.collection_picker(list_height, cx),
            Menu::Tracks { tracks, y } => {
                let popup_height = list_height + fixed_height + HEADER_HEIGHT;
                let max_top = height - popup_height - WINDOW_MARGIN;
                top = y.clamp(WINDOW_MARGIN, max_top.max(WINDOW_MARGIN));
                self.track_menu(tracks, list_height, cx)
            }
            Menu::ManageCollection(index) => self.manage_menu(*index, cx),
            Menu::CollectionName {
                editing,
                text,
                error,
                ..
            } => {
                width = width.max(324.);
                let (title, confirm_label) = if editing.is_some() {
                    ("Rename Collection", "Rename")
                } else {
                    ("New Collection", "Create")
                };
                let border = if error.is_some() { DANGER } else { BLUE };
                let input = row()
                    .h(px(36.))
                    .px(px(8.))
                    .bg(rgb(LCD))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(rgb(border))
                    .child(
                        label(format!("{text}│"), 16., TEXT)
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis_start(),
                    );
                column()
                    .p(px(8.))
                    .gap(px(12.))
                    .child(bold(title, 16., TEXT))
                    .child(input)
                    .when_some(error.clone(), |form, error| {
                        form.child(label(error, 14., DANGER).whitespace_normal())
                    })
                    .child(self.menu_buttons(confirm_label, false, cx))
            }
            Menu::ConfirmTrackRemoval(tracks) => {
                width = width.max(324.);
                let count = tracks.len();
                let description = if count == 1 {
                    "Remove this track from AllMusic and all collections? The file stays on disk."
                        .to_string()
                } else {
                    format!(
                        "Remove {count} tracks from AllMusic and all collections? The files stay on disk."
                    )
                };
                column()
                    .p(px(8.))
                    .gap(px(12.))
                    .child(bold("Remove from Library", 16., TEXT))
                    .child(label(description, 14., SECONDARY).whitespace_normal())
                    .child(self.menu_buttons("Remove", true, cx))
            }
            Menu::ConfirmCollectionDelete(index) => {
                let Some(collection) = self.state.collections.get(*index) else {
                    return div();
                };
                column()
                    .p(px(8.))
                    .gap(px(12.))
                    .child(bold("Delete Collection?", 16., TEXT))
                    .child(label(&collection.name, 15., CYAN).truncate())
                    .child(
                        label("All tracks stay in AllMusic.", 14., SECONDARY).whitespace_normal(),
                    )
                    .child(self.menu_buttons("Delete", true, cx))
            }
        };
        column()
            .absolute()
            .top(px(top))
            .right(px(WINDOW_MARGIN))
            .w(px(width))
            .p(px(MENU_INSET - 1.))
            .rounded(px(9.))
            .border_1()
            .border_color(rgb(0x51597c))
            .bg(rgb(0x1a1b26))
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.close_menu(cx);
            }))
            .child(content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn membership_distinguishes_none_mixed_and_all_for_selected_tracks() {
        let intro = 1;
        let solo = 3;
        let other = 4;
        let selection = [intro, solo];

        assert_eq!(membership(&[other], &selection), Membership::None);
        assert_eq!(membership(&[other, solo], &selection), Membership::Mixed);
        assert_eq!(
            membership(&[solo, other, intro], &selection),
            Membership::All
        );
    }

    #[test]
    fn include_on_click_is_true_for_mixed_membership_and_false_for_all() {
        let intro = 0;
        let solo = 5;
        let selection = [intro, solo];
        let partial = membership(&[intro], &selection);
        let complete = membership(&[intro, solo], &selection);

        assert!(partial.include_on_click());
        assert!(!complete.include_on_click());
    }
}
