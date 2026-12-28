use super::*;
use gpui::{
    Bounds, MouseDownEvent, PathBuilder, Pixels, Point, ScrollEvent, canvas, fill, point, size,
};

impl Knob {
    pub fn action(self, value: i32) -> Action {
        match self {
            Self::Speed => Action::Speed(f64::from(value) / 100.),
            Self::Transpose => Action::Transpose(value),
            Self::FineTune => Action::FineTune(value),
            Self::Volume => Action::Volume(value as f32 / 100.),
        }
    }
}

impl Knob {
    fn color(self) -> u32 {
        match self {
            Self::Speed => CYAN,
            Self::FineTune | Self::Transpose => PURPLE,
            Self::Volume => MINT,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Speed => "SPEED",
            Self::Transpose => "TRANSPOSE",
            Self::FineTune => "FINE TUNE",
            Self::Volume => "VOLUME",
        }
    }

    fn readout(self, value: i32) -> String {
        let sign = if value > 0 { "+" } else { "" };
        match self {
            Self::Speed => format!("{value}%"),
            Self::Transpose => format!("{sign}{value} st"),
            Self::FineTune => format!("{sign}{value} ¢"),
            Self::Volume => value.to_string(),
        }
    }
}

fn dial_point(center: Point<Pixels>, radius: f32, fraction: f32) -> Point<Pixels> {
    let degrees = fraction * 270. + 135.;
    let (sin, cos) = degrees.to_radians().sin_cos();
    center + point(px(radius * cos), px(radius * sin))
}

fn dial_arc(
    window: &mut Window,
    center: Point<Pixels>,
    radius: f32,
    from: f32,
    to: f32,
    color: u32,
) {
    if from == to {
        return;
    }
    let mut arc = PathBuilder::stroke(px(6.));
    arc.move_to(dial_point(center, radius, from));
    let span = to - from;
    for step in 1..=80 {
        let fraction = from + span * step as f32 / 80.;
        arc.line_to(dial_point(center, radius, fraction));
    }
    if let Ok(path) = arc.build() {
        window.paint_path(path, rgb(color));
    }
}

fn dial(knob: Knob, value: i32, diameter: f32) -> impl IntoElement {
    let fraction = knob.fraction(value);
    let zero = knob.fraction(0);
    let accent = if knob == Knob::Speed {
        BLUE
    } else {
        knob.color()
    };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = diameter / 2.;
            dial_arc(window, center, radius - 3., 0., 1., 0x363b54);
            dial_arc(window, center, radius - 3., zero, fraction, accent);
            let cap_size = px(diameter - 26.);
            let cap = Bounds::centered_at(center, size(cap_size, cap_size));
            window.paint_quad(
                fill(cap, gradient(0x494f6e, 0x23263a)).corner_radii(px(radius - 13.0)),
            );
            let mut needle = PathBuilder::stroke(px(3.));
            needle.move_to(dial_point(center, radius - 18., fraction));
            needle.line_to(dial_point(center, radius * 0.25, fraction));
            if let Ok(path) = needle.build() {
                window.paint_path(path, rgb(TEXT));
            }
        },
    )
    .size(px(diameter))
}

fn transport_icon(action: Action, paused: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let is_toggle = action == Action::Toggle;
            let ink = if is_toggle { 0x141724 } else { TEXT };
            let bar = |x: f32| {
                let origin = center + point(px(x), px(-7.));
                fill(Bounds::new(origin, size(px(4.), px(14.))), rgb(ink)).corner_radii(px(1.))
            };
            if is_toggle && !paused {
                window.paint_quad(bar(-6.));
                window.paint_quad(bar(2.));
                return;
            }
            let direction = if action == Action::Previous { -1. } else { 1. };
            let tip = if is_toggle { 8. } else { 4. };
            let mut triangle = PathBuilder::fill();
            triangle.move_to(center + point(px(-6. * direction), px(-7.)));
            triangle.line_to(center + point(px(tip * direction), px(0.)));
            triangle.line_to(center + point(px(-6. * direction), px(7.)));
            triangle.close();
            if let Ok(path) = triangle.build() {
                window.paint_path(path, rgb(ink));
            }
            if !is_toggle {
                let x = if direction > 0. { 5. } else { -9. };
                window.paint_quad(bar(x));
            }
        },
    )
    .size(px(22.))
}

impl PlayerView {
    fn control(&self, knob: Knob, value: i32, compact: bool, cx: &Context<Self>) -> Div {
        let diameter = if compact { 74. } else { 92. };
        let width = if compact { 95. } else { 104. };
        let (min, max) = knob.range();
        let dial = div()
            .id(knob.name())
            .cursor_move()
            .child(dial(knob, value, diameter))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    this.drag = Some(Drag::Adjust {
                        knob,
                        y: event.position.y.into(),
                        value,
                    });
                }),
            )
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, _| {
                let delta = event.delta.pixel_delta(px(16.)).y;
                if delta == px(0.) {
                    return;
                }
                let steps = if delta > px(0.) { 1 } else { -1 };
                this.dispatch(knob.action(knob.adjust(value, steps)));
            }))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, _| {
                if event.click_count() == 2 {
                    let default = match knob {
                        Knob::Speed => 100,
                        Knob::Volume => 80,
                        _ => 0,
                    };
                    this.dispatch(knob.action(default));
                }
            }));
        let limits = row()
            .justify_between()
            .w(px(diameter))
            .mt(px(-5.))
            .child(label(min.to_string(), 12., DIM))
            .child(label(max.to_string(), 12., DIM));
        let readout = row()
            .gap(px(6.))
            .child(
                bold(knob.readout(value), 15., knob.color())
                    .bg(rgb(LCD))
                    .rounded(px(5.))
                    .py(px(3.))
                    .px(px(8.)),
            )
            .when(knob == Knob::Speed, |row| {
                row.child(
                    key()
                        .id("reset-speed")
                        .h(px(22.))
                        .px(px(5.))
                        .child(bold("RESET", 11., TEXT))
                        .on_click(cx.listener(|this, _, _, _| this.dispatch(Action::Speed(1.)))),
                )
            });
        column()
            .w(px(width))
            .items_center()
            .gap(px(7.))
            .child(bold(knob.name(), 13., SECONDARY))
            .child(dial)
            .child(limits)
            .child(readout)
    }

    pub(super) fn deck(&self, compact: bool, cx: &Context<Self>) -> Div {
        let button = |id: &'static str, action: Action| {
            let is_toggle = action == Action::Toggle;
            let width = match (compact, is_toggle) {
                (true, true) => 62.,
                (true, false) => 46.,
                (false, true) => 92.,
                (false, false) => 66.,
            };
            key()
                .id(id)
                .w(px(width))
                .h(px(if compact { 60. } else { 74. }))
                .rounded(px(8.))
                .shadow_md()
                .when(is_toggle, |key| {
                    key.bg(gradient(0x89b4ff, 0x658ce2))
                        .border_color(rgb(0xb4d9ff))
                })
                .active(|style| style.opacity(0.7))
                .child(transport_icon(action.clone(), !self.state.playing))
                .on_click(cx.listener(move |this, _, _, _| this.dispatch(action.clone())))
        };
        let transport = row()
            .gap(px(8.))
            .child(button("previous", Action::Previous))
            .child(button("play-pause", Action::Toggle))
            .child(button("next", Action::Next));
        let speed = (self.state.speed * 100.).round() as i32;
        let volume = (self.state.volume * 100.).round() as i32;
        let knobs = row()
            .gap(px(if compact { 6. } else { 26. }))
            .child(self.control(Knob::Speed, speed, compact, cx))
            .child(self.control(Knob::Transpose, self.state.semitones, compact, cx))
            .child(self.control(Knob::FineTune, self.state.cents, compact, cx))
            .child(self.control(Knob::Volume, volume, compact, cx));
        row()
            .flex_1()
            .justify_between()
            .child(transport)
            .child(knobs)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_and_volume_percentages_reach_the_player_as_ratios() {
        let half_speed = 50;
        let quiet_volume = 24;
        assert_eq!(Knob::Speed.action(half_speed), Action::Speed(0.5));
        assert_eq!(Knob::Volume.action(quiet_volume), Action::Volume(0.24));
    }
}
