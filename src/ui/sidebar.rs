use super::*;
use gpui::{AnyElement, ClickEvent, DragMoveEvent, MouseDownEvent, ScrollStrategy, uniform_list};

impl Render for TrackDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        label(self.title.clone(), 13., TEXT)
            .font_family(DISPLAY_FONT)
            .max_w(px(240.))
            .p(px(8.))
            .bg(rgb(EDGE))
            .truncate()
            .rounded(px(6.))
    }
}

impl PlayerView {
    fn search(&self, cx: &Context<Self>) -> impl IntoElement {
        let prompt = if self.searching {
            format!("{}│", self.query)
        } else if self.query.is_empty() {
            "Search".to_string()
        } else {
            self.query.clone()
        };
        let color = if self.searching { BLUE } else { DIM };
        row()
            .id("filter")
            .h(px(32.))
            .mx(px(16.))
            .mb(px(8.))
            .cursor_text()
            .border_b_1()
            .border_color(rgb(if self.searching { BLUE } else { EDGE }))
            .child(label(prompt, 15., color).flex_1().min_w_0().truncate())
            .when(!self.query.is_empty(), |row| {
                row.child(
                    bold("×", 15., DIM)
                        .id("clear-filter")
                        .cursor_pointer()
                        .px(px(4.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.query.clear();
                            this.search_changed();
                            cx.notify()
                        })),
                )
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.searching = true;
                    cx.notify();
                }),
            )
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                if this.searching {
                    this.searching = false;
                    cx.notify();
                }
            }))
    }

    fn track_row(
        &self,
        number: usize,
        index: usize,
        selection: &Rc<[usize]>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let track = &self.state.tracks[index];
        let title = track.title();
        let current = self.state.selected == Some(index);
        let selected = selection.contains(&index);
        let tracks = if selected {
            Rc::clone(selection)
        } else {
            Rc::from([index])
        };
        let drag_title = if tracks.len() > 1 {
            format!("{} tracks", tracks.len())
        } else {
            title.clone()
        };
        let drag = TrackDrag {
            tracks,
            title: drag_title,
        };
        let active_color = if selected { TEXT } else { DIM };
        let (artist, song) = title.split_once(" - ").unwrap_or(("", &title));
        let time = clock(track.duration);
        let duration = &time[..time.len() - 4];
        let info = column()
            .min_w_0()
            .flex_1()
            .child(bold(song, 15., TEXT).line_height(px(18.)).truncate())
            .when(!artist.is_empty(), |info| {
                info.child(
                    label(artist, 13., SECONDARY)
                        .line_height(px(16.))
                        .truncate(),
                )
            });
        let remove = bold("×", 16., SECONDARY)
            .id(("remove", index))
            .px(px(3.))
            .opacity(0.)
            .group_hover("track", |style| style.opacity(1.))
            .hover(|style| style.text_color(rgb(0xf7768e)))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.remove_tracks(vec![index], cx);
            }));
        row()
            .id(("track", index))
            .group("track")
            .h(px(42.))
            .w_full()
            .pl(px(8.))
            .pr(px(4.))
            .gap(px(6.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(EDGE)))
            .when(selected, |row| row.bg(rgb(0x283457)))
            .when(current, |row| row.border_l_2().border_color(rgb(BLUE)))
            .child(label(format!("{number:03}"), 12., active_color))
            .child(info)
            .child(label(duration, 12., active_color))
            .child(remove)
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                let modifiers = event.modifiers();
                let current = this.state.selected;
                if modifiers.shift {
                    this.selection
                        .extend(&this.visible_tracks(), current, index);
                } else if modifiers.control || modifiers.platform {
                    this.selection.toggle(current, index);
                } else {
                    this.selection = Selection::default();
                    this.dispatch(Action::Select(index, event.click_count() == 2));
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let selected = this
                        .selection
                        .selected(&this.visible_tracks(), this.state.selected);
                    let tracks = if selected.contains(&index) {
                        selected
                    } else {
                        this.selection.replace(&[index]);
                        vec![index]
                    };
                    let y = f32::from(event.position.y);
                    this.show_menu(Menu::Tracks { tracks, y }, cx);
                }),
            )
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .when(self.query.is_empty(), |row| {
                row.drag_over::<TrackDrag>(|style, _, _, _| style.bg(rgb(0x414868)))
                    .on_drop(cx.listener(move |this, drag: &TrackDrag, _, cx| {
                        if let [from] = drag.tracks.as_ref()
                            && *from != index
                        {
                            this.selection = Selection::default();
                            this.dispatch(Action::Move(*from, index));
                            cx.notify();
                        }
                    }))
            })
            .into_any_element()
    }

    fn track_list(&mut self, visible: Vec<usize>, cx: &Context<Self>) -> Div {
        let selection: Rc<[usize]> = self
            .selection
            .selected(&visible, self.state.selected)
            .into();
        let list = column().flex_1().min_h_0().px(px(8.));
        if visible.is_empty() {
            let text = if !self.query.is_empty() {
                "No matching tracks"
            } else if self.state.active_collection.is_some() {
                "Right-click a track in AllMusic to add it here."
            } else {
                "Add files or a folder"
            };
            return list.items_center().justify_center().child(
                label(text, 14., DIM)
                    .px(px(12.))
                    .text_center()
                    .whitespace_normal(),
            );
        }
        if self.last_selection != self.state.selected {
            self.last_selection = self.state.selected;
            let selected = visible
                .iter()
                .position(|index| Some(*index) == self.state.selected);
            if let Some(index) = selected {
                self.scroll.scroll_to_item(index, ScrollStrategy::Center);
            }
        }
        let count = visible.len();
        let render = cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
            range
                .map(|row| this.track_row(row + 1, visible[row], &selection, cx))
                .collect::<Vec<_>>()
        });
        list.child(
            uniform_list("tracks", count, render)
                .track_scroll(&self.scroll)
                .size_full(),
        )
    }

    pub(super) fn sidebar(&mut self, width: f32, visible: Vec<usize>, cx: &Context<Self>) -> Div {
        let hide = bold("◧", 16., SECONDARY)
            .id("hide-playlist")
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.sidebar_open = false;
                this.searching = false;
                cx.notify();
            }));
        let active = self
            .state
            .active_collection
            .and_then(|index| self.state.collections.get(index));
        let (name, count) = match active {
            Some(collection) => (collection.name.as_str(), collection.tracks.len()),
            None => ("AllMusic", self.state.tracks.len()),
        };
        let picker = row()
            .id("collection-picker")
            .h(px(34.))
            .min_w_0()
            .flex_1()
            .gap(px(8.))
            .px(px(9.))
            .bg(rgb(LCD))
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(EDGE))
            .hover(|style| style.border_color(rgb(BLUE)))
            .cursor_pointer()
            .child(bold(name, 16., TEXT).flex_1().min_w_0().truncate())
            .child(label(count.to_string(), 13., SECONDARY))
            .child(label("▾", 14., BLUE))
            .on_click(cx.listener(|this, _, _, cx| this.show_menu(Menu::Collections, cx)))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<TrackDrag>, _, cx| {
                    if this.menu.is_none() && event.bounds.contains(&event.event.position) {
                        this.show_menu(Menu::Collections, cx);
                    }
                }),
            );
        let create = key()
            .id("create-collection")
            .w(px(30.))
            .child(bold("+", 18., CYAN))
            .on_click(
                cx.listener(|this, _, _, cx| this.prompt_collection_name(None, Vec::new(), cx)),
            );
        let header = row()
            .px(px(14.))
            .pt(px(14.))
            .pb(px(8.))
            .gap(px(10.))
            .child(picker)
            .child(create)
            .child(hide);
        let add = |name: &'static str, action: Action| {
            key()
                .id(name)
                .flex_1()
                .child(bold(name, 13., TEXT))
                .on_click(cx.listener(move |this, _, _, _| this.dispatch(action.clone())))
        };
        let footer = row()
            .gap(px(8.))
            .p(px(16.))
            .child(add("+  FILES", Action::AddFiles))
            .child(add("+  FOLDER", Action::AddFolder));
        column()
            .w(px(width))
            .h_full()
            .bg(rgb(PANEL))
            .border_l_1()
            .border_color(rgb(EDGE))
            .child(header)
            .child(self.search(cx))
            .child(self.track_list(visible, cx))
            .child(footer)
    }
}
