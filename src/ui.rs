mod collection_actions;
pub mod controls;
mod deck;
mod display;
mod lcd;
pub mod menus;
pub mod selection;
pub mod sidebar;

use gpui::{
    App, Context, Div, ExternalPaths, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    MouseMoveEvent, Render, UniformListScrollHandle, Window, div, linear_color_stop,
    linear_gradient, prelude::*, px, rgb,
};
use std::{cell::Cell, rc::Rc, sync::mpsc::Sender};

use crate::view::{Action, State};
use collection_actions::Menu;
use controls::{Knob, Waveform, clock};
use selection::{Direction, Selection};

const TEXT: u32 = 0xc0caf5;
const SECONDARY: u32 = 0xa9b1d6;
const DIM: u32 = 0x929ac2;
const PANEL: u32 = 0x16161e;
const LCD: u32 = 0x111320;
const EDGE: u32 = 0x292e42;
const BLUE: u32 = 0x7aa2f7;
const CYAN: u32 = 0x7dcfff;
const PURPLE: u32 = 0xbb9af7;
const MINT: u32 = 0x73daca;

const DISPLAY_FONT: &str = "DotMatrix Sans";

fn row() -> Div {
    div().flex().items_center()
}

fn column() -> Div {
    div().flex().flex_col()
}

fn label(value: impl Into<String>, size: f32, color: u32) -> Div {
    div()
        .text_size(px(size))
        .text_color(rgb(color))
        .whitespace_nowrap()
        .child(value.into())
}

fn bold(value: impl Into<String>, size: f32, color: u32) -> Div {
    label(value, size, color).font_weight(FontWeight::BOLD)
}

fn gradient(top: u32, bottom: u32) -> gpui::Background {
    linear_gradient(
        180.,
        linear_color_stop(rgb(top), 0.),
        linear_color_stop(rgb(bottom), 1.),
    )
}

fn key() -> Div {
    row()
        .justify_center()
        .h(px(32.))
        .rounded(px(6.))
        .cursor_pointer()
        .bg(gradient(0x363b54, EDGE))
        .border_t_1()
        .border_color(rgb(0x51597c))
        .shadow_sm()
        .hover(|button| button.opacity(0.8))
}

fn edit_text(text: &mut String, event: &KeyDownEvent, cx: &App) -> bool {
    let key = &event.keystroke;
    if key.modifiers.platform || key.modifiers.control {
        if key.key == "v"
            && let Some(value) = cx.read_from_clipboard().and_then(|item| item.text())
        {
            text.extend(value.chars().filter(|ch| !ch.is_control()));
            return true;
        }
        return false;
    }
    match key.key.as_str() {
        "backspace" => {
            text.pop();
        }
        "space" => text.push(' '),
        _ => {
            let Some(value) = &key.key_char else {
                return false;
            };
            text.extend(value.chars().filter(|ch| !ch.is_control()));
        }
    }
    true
}

enum Drag {
    Seek,
    Adjust { knob: Knob, y: f32, value: i32 },
}

#[derive(Clone)]
struct TrackDrag {
    tracks: Rc<[usize]>,
    title: String,
}

pub struct PlayerView {
    menu: Option<Menu>,
    collection_cursor: Option<usize>,
    collection_scroll: gpui::ScrollHandle,
    selection: Selection,
    pub state: State,
    actions: Sender<Action>,
    focus: FocusHandle,
    waveform: Rc<Cell<Option<Waveform>>>,
    drag: Option<Drag>,
    sidebar_open: bool,
    query: String,
    searching: bool,
    scroll: UniformListScrollHandle,
    last_selection: Option<usize>,
}

impl PlayerView {
    pub fn new(actions: Sender<Action>, cx: &mut Context<Self>) -> Self {
        Self {
            state: State::default(),
            menu: None,
            collection_cursor: None,
            collection_scroll: gpui::ScrollHandle::new(),
            selection: Selection::default(),
            actions,
            focus: cx.focus_handle(),
            waveform: Rc::default(),
            drag: None,
            sidebar_open: true,
            query: String::new(),
            searching: false,
            scroll: UniformListScrollHandle::new(),
            last_selection: None,
        }
    }

    fn dispatch(&self, action: Action) {
        let _ = self.actions.send(action);
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let shortcut = key.modifiers.platform || key.modifiers.control;
        let name = key.key.as_str();
        if self.menu.is_some() && name == "escape" {
            self.close_menu(cx);
            return;
        }
        if matches!(
            self.menu,
            Some(
                Menu::CollectionName { .. }
                    | Menu::ConfirmCollectionDelete(_)
                    | Menu::ConfirmTrackRemoval(_)
            )
        ) {
            if name == "enter" && !event.is_held {
                self.confirm_menu(cx);
            } else if let Some(Menu::CollectionName { text, error, .. }) = &mut self.menu
                && edit_text(text, event, cx)
            {
                *error = None;
                cx.notify();
            }
            return;
        }
        if shortcut && key.modifiers.shift && name.eq_ignore_ascii_case("n") {
            self.prompt_collection_name(None, Vec::new(), cx);
            return;
        }
        if shortcut && name == "f" {
            self.menu = None;
            self.sidebar_open = true;
            self.searching = true;
            cx.notify();
            return;
        }
        if shortcut && name == "a" && self.menu.is_none() {
            self.sidebar_open = true;
            self.searching = false;
            self.selection.replace(&self.visible_tracks());
            cx.notify();
            return;
        }
        if self.sidebar_open && !shortcut && !key.modifiers.shift && !key.modifiers.alt {
            match name {
                "up" => return self.move_selection(Direction::Up, cx),
                "down" => return self.move_selection(Direction::Down, cx),
                "enter" if !self.searching && !event.is_held => {
                    self.activate_selection(cx);
                    return;
                }
                _ => {}
            }
        }
        if self.searching {
            match name {
                "escape" => {
                    self.query.clear();
                    self.searching = false;
                    self.search_changed();
                }
                "enter" => self.searching = false,
                _ => {
                    if edit_text(&mut self.query, event, cx) {
                        self.search_changed();
                    }
                }
            }
            cx.notify();
            return;
        }
        if !shortcut && name == "space" && !event.is_held {
            self.dispatch(Action::Toggle);
            return;
        }
        if self.menu.is_some() {
            return;
        }
        if name == "delete" && !event.is_held && self.sidebar_open {
            let tracks = self
                .selection
                .selected(&self.visible_tracks(), self.state.selected);
            self.remove_tracks(tracks, cx);
        } else if name == "escape" {
            self.selection.replace(&[]);
            if !self.query.is_empty() {
                self.query.clear();
                self.search_changed();
            }
            self.dispatch(Action::Dismiss);
            cx.notify();
        }
    }

    fn seek(&self, x: f32) {
        if let Some(wave) = self.waveform.get() {
            self.dispatch(Action::Seek(wave.seek(x)));
        }
    }

    fn drag_pointer(&mut self, event: &MouseMoveEvent, _: &mut Window, _: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        match self.drag {
            Some(Drag::Seek) => self.seek(event.position.x.into()),
            Some(Drag::Adjust { knob, y, value }) => {
                let distance = y - f32::from(event.position.y);
                let pixels_per_step = if knob == Knob::Transpose { 6. } else { 1.5 };
                let steps = (distance / pixels_per_step).round() as i32;
                self.dispatch(knob.action(knob.adjust(value, steps)));
            }
            None => {}
        }
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let logo = row()
            .gap(px(4.))
            .child(bold("B T", 17., TEXT))
            .child(bold("·", 18., BLUE))
            .child(bold("P L A Y E R", 17., TEXT));
        row()
            .h(px(36.))
            .gap(px(12.))
            .child(logo)
            .child(
                div().flex_1().min_w_0().id("notice").when_some(
                    self.state
                        .message
                        .clone()
                        .or_else(|| self.state.import_notice.clone()),
                    |this, message| {
                        this.cursor_pointer()
                            .child(label(format!("{message}  ×"), 14., 0xe0af68).truncate())
                            .on_click(cx.listener(|this, _, _, _| this.dispatch(Action::Dismiss)))
                    },
                ),
            )
            .when(self.state.has_video && !self.state.video_open, |header| {
                header.child(
                    key()
                        .id("video")
                        .px(px(14.))
                        .child(bold("OPEN VIDEO", 13., TEXT))
                        .on_click(cx.listener(|this, _, _, _| this.dispatch(Action::OpenVideo))),
                )
            })
            .when(!self.sidebar_open, |header| {
                header.child(
                    key()
                        .id("playlist")
                        .px(px(14.))
                        .child(bold("PLAYLIST", 13., TEXT))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.sidebar_open = true;
                            cx.notify()
                        })),
                )
            })
    }
}

impl Render for PlayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let width = f32::from(window.viewport_size().width);
        let height = f32::from(window.viewport_size().height);
        let sidebar_width = if self.sidebar_open {
            (width * 0.273).clamp(228., 380.)
        } else {
            0.
        };
        let compact = width - sidebar_width < 790.;
        let padding = if compact { 14. } else { 26. };
        let visible = self.visible_tracks();
        let rack = column()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(padding))
            .py(px(20.))
            .bg(gradient(0x24283b, 0x1a1b26))
            .child(self.header(cx))
            .child(self.display(height, &visible, cx))
            .child(self.deck(compact, cx).mt(px(14.)));
        row()
            .size_full()
            .font_family(DISPLAY_FONT)
            .text_color(rgb(TEXT))
            .bg(rgb(PANEL))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_drop(cx.listener(|this, files: &ExternalPaths, _, _| {
                this.dispatch(Action::Import(files.paths().to_vec()));
            }))
            .on_mouse_move(cx.listener(Self::drag_pointer))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.drag = None),
            )
            .child(rack)
            .when(self.sidebar_open, |root| {
                root.child(self.sidebar(sidebar_width, visible, cx))
            })
            .when(self.menu.is_some(), |root| {
                root.child(self.menu_overlay(sidebar_width, height, cx))
            })
    }
}
