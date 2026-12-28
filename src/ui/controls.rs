#[derive(Clone, Copy)]
pub struct Waveform {
    pub left: f32,
    pub width: f32,
    pub duration: f64,
}

impl Waveform {
    pub fn marker_x(self, seconds: f64) -> f32 {
        if self.duration <= 0.0 {
            return self.left;
        }
        let fraction = seconds / self.duration;
        let offset = fraction.clamp(0.0, 1.0) as f32 * self.width;
        self.left + offset
    }

    pub fn seek(self, x: f32) -> f64 {
        let offset = x - self.left;
        let fraction = f64::from(offset) / f64::from(self.width);
        fraction.clamp(0.0, 1.0) * self.duration
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Knob {
    Speed,
    Transpose,
    FineTune,
    Volume,
}

impl Knob {
    pub fn fraction(self, value: i32) -> f32 {
        let (min, max) = self.range();
        let span = (max - min) as f32;
        let offset = (value.clamp(min, max) - min) as f32;
        offset / span
    }

    pub fn range(self) -> (i32, i32) {
        match self {
            Self::Speed => (25, 150),
            Self::Transpose => (-12, 12),
            Self::FineTune => (-50, 50),
            Self::Volume => (0, 100),
        }
    }

    pub fn adjust(self, value: i32, steps: i32) -> i32 {
        let (min, max) = self.range();
        let requested = value + steps;
        requested.clamp(min, max)
    }
}

/// Seven-segment layout clockwise from the top, ending with the middle segment.
pub fn segments(digit: char) -> [bool; 7] {
    let active = match digit {
        '0' => "abcdef",
        '1' => "bc",
        '2' => "abdeg",
        '3' => "abcdg",
        '4' => "bcfg",
        '5' => "acdfg",
        '6' => "acdefg",
        '7' => "abc",
        '8' => "abcdefg",
        '9' => "abcdfg",
        _ => "",
    };
    ['a', 'b', 'c', 'd', 'e', 'f', 'g'].map(|bar| active.contains(bar))
}

pub fn clock(seconds: f64) -> String {
    let millis = (seconds * 1000.).round() as u64;
    let minutes = millis / 60_000;
    let seconds = millis / 1000 % 60;
    let fraction = millis % 1000;
    format!("{minutes:02}:{seconds:02}.{fraction:03}")
}

pub fn waveform_columns(peaks: &[f32], count: usize) -> Vec<f32> {
    if peaks.is_empty() {
        return vec![];
    }
    let mut columns = Vec::with_capacity(count);
    for index in 0..count {
        let first = index * peaks.len() / count;
        let end = (index + 1) * peaks.len() / count;
        let range = first..end.max(first + 1);
        let peak = peaks[range].iter().copied().fold(0., f32::max);
        columns.push(peak);
    }
    columns
}

pub fn track_counter(visible: &[usize], selected: Option<usize>) -> String {
    if visible.is_empty() {
        return "0/0".into();
    }
    let total = visible.len();
    match visible.iter().position(|&index| Some(index) == selected) {
        Some(row) => format!("{}/{total}", row + 1),
        None => format!("–/{total}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_counter_follows_filtered_order_and_marks_a_track_outside_the_list() {
        let visible = [5, 2];
        assert_eq!(track_counter(&visible, Some(2)), "2/2");
        assert_eq!(track_counter(&visible, Some(4)), "–/2");
        assert_eq!(track_counter(&[], None), "0/0");
    }

    #[test]
    fn digits_other_than_zero_and_eight_light_standard_lcd_segment_counts() {
        let digits = ['1', '2', '3', '4', '5', '6', '7', '9'];
        let lit_segments =
            digits.map(|digit| segments(digit).into_iter().filter(|lit| *lit).count());
        assert_eq!(lit_segments, [2, 5, 5, 4, 5, 6, 3, 6]);
    }

    #[test]
    fn zero_and_eight_differ_only_by_the_middle_lcd_segment() {
        let zero = '0';
        let eight = '8';
        assert_eq!(segments(zero), [true, true, true, true, true, true, false]);
        assert_eq!(segments(eight), [true; 7]);
    }

    #[test]
    fn waveform_columns_keep_the_loudest_attack_in_each_time_slice() {
        let peaks = [0.4, 0.9, 0.1, 0.2, 0.3, 0.7];
        let columns = 2;
        assert_eq!(waveform_columns(&peaks, columns), [0.9, 0.7]);
    }

    #[test]
    fn knob_fraction_centers_zero_transpose_and_starts_minimum_speed_at_zero() {
        let transpose = Knob::Transpose;
        let original_pitch = 0;
        assert_eq!(transpose.fraction(original_pitch), 0.5);
        let slowest_speed = 25;
        assert_eq!(Knob::Speed.fraction(slowest_speed), 0.0);
    }

    #[test]
    fn clock_carries_rounded_milliseconds_into_the_next_minute() {
        let end_of_minute = 59.9997;
        assert_eq!(clock(end_of_minute), "01:00.000");
    }

    #[test]
    fn transpose_fine_tune_and_volume_knobs_clamp_at_their_limits() {
        let transpose = Knob::Transpose;
        let fine = Knob::FineTune;
        let volume = Knob::Volume;
        assert_eq!(transpose.adjust(11, 2), 12);
        assert_eq!(transpose.adjust(-10, -4), -12);
        assert_eq!(fine.adjust(49, 4), 50);
        assert_eq!(fine.adjust(-49, -3), -50);
        assert_eq!(volume.adjust(99, 5), 100);
        assert_eq!(volume.adjust(1, -4), 0);
    }

    #[test]
    fn speed_knob_steps_by_percentage_points_within_25_to_150() {
        let speed = Knob::Speed;
        let half_speed = 50;
        assert_eq!(speed.adjust(half_speed, 1), 51);
        assert_eq!(speed.adjust(half_speed, -80), 25);
        assert_eq!(speed.adjust(half_speed, 130), 150);
    }

    #[test]
    fn empty_waveform_keeps_markers_at_the_left_edge() {
        let empty = Waveform {
            left: 35.0,
            width: 600.0,
            duration: 0.0,
        };
        assert_eq!(empty.marker_x(0.0), 35.0);
    }

    #[test]
    fn waveform_maps_start_and_playhead_positions_independently() {
        let waveform = Waveform {
            left: 50.0,
            width: 600.0,
            duration: 300.0,
        };
        let start = 95.0;
        let playing = 122.0;
        assert_eq!(waveform.marker_x(start), 240.0);
        assert_eq!(waveform.marker_x(playing), 294.0);
    }

    #[test]
    fn seeking_past_waveform_edges_clamps_to_track_bounds() {
        let waveform = Waveform {
            left: 20.0,
            width: 800.0,
            duration: 305.0,
        };
        let before_track = 15.0;
        let after_track = 900.0;
        assert_eq!(waveform.seek(before_track), 0.0);
        assert_eq!(waveform.seek(after_track), 305.0);
    }

    #[test]
    fn clicking_the_waveform_seeks_relative_to_the_left_edge() {
        let waveform = Waveform {
            left: 46.0,
            width: 780.0,
            duration: 400.0,
        };
        let quarter_way = 241.0;
        assert_eq!(waveform.seek(quarter_way), 100.0);
    }
}
