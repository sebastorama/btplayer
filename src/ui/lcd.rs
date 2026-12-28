use super::*;
use controls::segments;
use gpui::{Bounds, BoxShadow, PathBuilder, Pixels, Point, canvas, fill, point, rgba, size};

// Segment centers (x, y, vertical) clockwise from the top, ending with the middle.
const BARS: [(f32, f32, bool); 7] = [
    (13., 2., false),
    (24., 12., true),
    (24., 32., true),
    (13., 42., false),
    (2., 32., true),
    (2., 12., true),
    (13., 22., false),
];

fn glow(window: &mut Window, bounds: Bounds<Pixels>, scale: f32) {
    let shadow = BoxShadow {
        color: rgba(0x559fff88).into(),
        offset: Point::default(),
        blur_radius: px(6. * scale),
        spread_radius: px(0.8 * scale),
        inset: false,
    };
    window.paint_drop_shadows(bounds, px(2. * scale).into(), &[shadow]);
}

fn digit(window: &mut Window, origin: Point<Pixels>, ch: char, scale: f32, color: u32) {
    let mut lit = PathBuilder::fill();
    let mut dim = PathBuilder::fill();
    for ((x, y, vertical), active) in BARS.into_iter().zip(segments(ch)) {
        let bar = if active { &mut lit } else { &mut dim };
        let half_length = if vertical { 8.8 } else { 9.8 };
        let tip = half_length - 2.;
        let outline = [
            (-half_length, 0.),
            (-tip, -2.),
            (tip, -2.),
            (half_length, 0.),
            (tip, 2.),
            (-tip, 2.),
        ];
        let project = |along: f32, across: f32| {
            let (dx, dy) = if vertical {
                (across, along)
            } else {
                (along, across)
            };
            let local_y = y + dy;
            let slant = (44. - local_y) * 0.095;
            origin + point(px((x + dx + slant) * scale), px(local_y * scale))
        };
        if active {
            let (width, height) = if vertical {
                (4., half_length * 2.)
            } else {
                (half_length * 2., 4.)
            };
            let bounds =
                Bounds::centered_at(project(0., 0.), size(px(width * scale), px(height * scale)));
            glow(window, bounds, scale);
        }
        bar.move_to(project(outline[0].0, outline[0].1));
        for &(along, across) in &outline[1..] {
            bar.line_to(project(along, across));
        }
        bar.close();
    }
    for (builder, fill_color) in [(dim, 0x192337), (lit, color)] {
        if let Ok(path) = builder.build() {
            window.paint_path(path, rgb(fill_color));
        }
    }
}

fn dot(window: &mut Window, center: Point<Pixels>) {
    let bounds = Bounds::centered_at(center, size(px(4.5), px(4.5)));
    glow(window, bounds, 1.);
    window.paint_quad(fill(bounds, rgb(0xa8d5ff)).corner_radii(px(1.)));
}

pub(super) fn time(seconds: f64) -> Div {
    let reading = clock(seconds);
    let extra_digits = reading.len().saturating_sub(9);
    let width = 237. + extra_digits as f32 * 32.;
    let digits = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let mut cursor = bounds.origin + point(px(12.), px(10.));
            let mut scale = 1.;
            for ch in reading.chars() {
                match ch {
                    ':' => {
                        dot(window, cursor + point(px(7.), px(14.)));
                        dot(window, cursor + point(px(5.5), px(30.)));
                        cursor.x += px(14.);
                    }
                    '.' => {
                        dot(window, cursor + point(px(3.), px(41.5)));
                        cursor.x += px(11.);
                        scale = 0.60;
                        cursor.y += px(44. * (1. - scale));
                    }
                    _ => {
                        let color = if scale == 1. { 0xb9ddff } else { 0x8fbdf4 };
                        digit(window, cursor, ch, scale, color);
                        cursor.x += px(32. * scale);
                    }
                }
            }
        },
    )
    .size_full();
    div()
        .w(px(width))
        .h(px(64.))
        .rounded(px(7.))
        .bg(gradient(0x03050d, 0x2c3551))
        .p(px(1.))
        .child(
            div()
                .size_full()
                .rounded(px(6.))
                .bg(gradient(0x060a14, 0x10182a))
                .child(digits),
        )
}
