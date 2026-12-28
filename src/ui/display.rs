use super::*;
use gpui::{Bounds, MouseDownEvent, canvas, fill, point, relative, size};

use controls::waveform_columns;

fn marker_label(name: &'static str, position: f64, duration: f64, color: u32) -> Div {
    let is_start = name == "START";
    let fraction = (position / duration).clamp(0., 1.) as f32;
    let align_left = if is_start {
        fraction > 0.1
    } else {
        fraction > 0.9
    };
    let offset = if align_left { -48. } else { 5. };
    bold(name, 12., color)
        .absolute()
        .left(relative(fraction))
        .ml(px(offset))
        .w(px(43.))
        .text_center()
        .bg(rgb(LCD))
        .rounded(px(3.))
        .when(is_start, |tag| tag.top_0())
        .when(!is_start, |tag| tag.bottom_0())
}

fn ruler(duration: f64) -> Div {
    let ticks = 6;
    let mut labels = row().w_full().justify_between().my(px(6.));
    for index in 0..=ticks {
        let seconds = duration * f64::from(index) / f64::from(ticks);
        let whole_seconds = seconds as u64;
        let time = format!("{}:{:02}", whole_seconds / 60, whole_seconds % 60);
        labels = labels.child(label(time, 13., DIM));
    }
    labels
}

impl PlayerView {
    fn waveform(&self, cx: &Context<Self>) -> Div {
        let duration = self.state.duration;
        let container = div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden();
        if duration <= 0. {
            self.waveform.set(None);
            return container
                .flex()
                .justify_center()
                .items_center()
                .child(label("Drop audio, video or a folder here", 15., SECONDARY));
        }

        let peaks = self.state.peaks.clone();
        let layout = self.waveform.clone();
        let start = self.state.start;
        let position = self.state.position;
        let waveform = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let width = f32::from(bounds.size.width);
                if width <= 0. {
                    return;
                }
                let left = f32::from(bounds.origin.x);
                let top = f32::from(bounds.origin.y);
                let height = f32::from(bounds.size.height);
                let wave = Waveform {
                    left,
                    width,
                    duration,
                };
                layout.set(Some(wave));
                let start_x = wave.marker_x(start);
                let play_x = wave.marker_x(position);
                let count = (width / 4.).floor() as usize;
                let offset = (width - count as f32 * 4.) / 2.;
                for (index, peak) in waveform_columns(&peaks, count).into_iter().enumerate() {
                    let x = left + offset + index as f32 * 4.;
                    let amplitude = (height * peak * 0.97).max(3.);
                    let y = top + (height - amplitude) / 2.;
                    let color = if x < start_x {
                        0x46547d
                    } else if x < play_x {
                        PURPLE
                    } else {
                        BLUE
                    };
                    let rect = Bounds::new(point(px(x), px(y)), size(px(3.), px(amplitude)));
                    window.paint_quad(fill(rect, rgb(color)));
                }
                for (x, color) in [(start_x, PURPLE), (play_x, 0xe1e7ff)] {
                    let x = x.min(left + width - 2.);
                    let line = Bounds::new(point(px(x), px(top)), size(px(2.), px(height)));
                    window.paint_quad(fill(line, rgb(color)));
                }
            },
        )
        .size_full();

        container
            .cursor_pointer()
            .child(waveform)
            .child(marker_label("START", start, duration, PURPLE))
            .child(marker_label("PLAY", position, duration, TEXT))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, _| {
                    this.drag = Some(Drag::Seek);
                    this.seek(event.position.x.into());
                }),
            )
    }

    fn readout(&self) -> Div {
        let time = lcd::time(self.state.position);
        let info = |name: &'static str, value: String, color| {
            row()
                .justify_between()
                .w(px(150.))
                .child(label(name, 14., SECONDARY))
                .child(bold(value, 14., color))
        };
        let speed = format!("{:.0}%", self.state.speed * 100.);
        let values = column()
            .child(info("TOTAL", clock(self.state.duration), CYAN))
            .child(info("START", clock(self.state.start), PURPLE))
            .child(info("SPEED", speed, CYAN));
        row()
            .justify_between()
            .mt(px(14.))
            .pt(px(9.))
            .border_t_1()
            .border_color(rgb(EDGE))
            .child(time)
            .child(values)
    }

    pub(super) fn display(&self, height: f32, visible: &[usize], cx: &Context<Self>) -> Div {
        let counter = controls::track_counter(visible, self.state.selected);
        let selected = self
            .state
            .selected
            .and_then(|index| self.state.tracks.get(index));
        let name = selected.map_or_else(|| "No track selected".to_owned(), |track| track.title());
        let title = row()
            .gap(px(12.))
            .child(
                bold(name.to_uppercase(), 15., TEXT)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            )
            .child(label(counter, 15., SECONDARY));
        column()
            .h(px(height * 0.48))
            .mt(px(16.))
            .px(px(20.))
            .py(px(16.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgb(0x090b12))
            .bg(rgb(LCD))
            .child(title)
            .child(ruler(self.state.duration))
            .child(self.waveform(cx))
            .child(self.readout())
    }
}
