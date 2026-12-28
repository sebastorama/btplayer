#[derive(Default)]
pub struct Transport {
    pub position: f64,
    pub start: f64,
    pub playing: bool,
    pub duration: f64,
}

impl Transport {
    pub fn new(duration: f64, start: f64) -> Self {
        if !duration.is_finite() || duration <= 0.0 {
            return Self::default();
        }
        let mut transport = Self {
            duration,
            ..Self::default()
        };
        transport.seek(start);
        transport
    }

    pub fn toggle(&mut self) {
        if self.duration == 0.0 {
            return;
        }
        if self.playing {
            self.playing = false;
            return;
        }
        self.position = self.start;
        self.playing = true;
    }

    pub fn seek(&mut self, seconds: f64) {
        if !seconds.is_finite() {
            return;
        }
        self.start = seconds.clamp(0.0, self.duration);
        self.position = self.start;
    }

    pub fn update(&mut self, position: f64, ended: bool) {
        if !self.playing {
            return;
        }
        if ended {
            self.playing = false;
            self.position = self.start;
            return;
        }
        if !position.is_finite() {
            return;
        }
        self.position = position.clamp(0.0, self.duration);
    }
}

#[cfg(test)]
mod tests {
    use super::Transport;

    #[test]
    fn opens_paused_at_the_saved_start() {
        let duration = 180.0;
        let saved_start = 90.0;

        let transport = Transport::new(duration, saved_start);

        assert!(!transport.playing);
        assert_eq!(transport.duration, duration);
        assert_eq!(transport.start, saved_start);
        assert_eq!(transport.position, saved_start);
    }

    #[test]
    fn pauses_at_the_current_position() {
        let saved_start = 90.0;
        let pause_position = 105.0;
        let mut transport = Transport::new(180.0, saved_start);

        transport.toggle();
        assert!(transport.playing);
        transport.update(pause_position, false);
        transport.toggle();

        assert!(!transport.playing);
        assert_eq!(transport.position, pause_position);
        assert_eq!(transport.start, saved_start);
    }

    #[test]
    fn playing_again_returns_to_the_saved_start() {
        let saved_start = 90.0;
        let pause_position = 105.0;
        let mut transport = Transport::new(180.0, saved_start);
        transport.toggle();
        transport.update(pause_position, false);
        transport.toggle();
        assert_eq!(transport.position, pause_position);

        transport.toggle();

        assert!(transport.playing);
        assert_eq!(transport.position, saved_start);
    }

    #[test]
    fn seeking_during_playback_sets_a_new_start_without_pausing() {
        let saved_start = 90.0;
        let new_start = 130.0;
        let mut transport = Transport::new(180.0, saved_start);
        transport.toggle();
        assert!(transport.playing);
        assert_eq!(transport.start, saved_start);

        transport.seek(new_start);

        assert!(transport.playing);
        assert_eq!(transport.position, new_start);
        assert_eq!(transport.start, new_start);
    }

    #[test]
    fn seeking_while_paused_ignores_late_playback_updates() {
        let saved_start = 90.0;
        let stale_position = 105.0;
        let new_start = 130.0;
        let mut transport = Transport::new(180.0, saved_start);
        assert!(!transport.playing);

        transport.seek(new_start);
        transport.update(stale_position, false);

        assert!(!transport.playing);
        assert_eq!(transport.position, new_start);
        assert_eq!(transport.start, new_start);
    }

    #[test]
    fn finishing_the_track_stops_playback_and_cues_the_saved_start() {
        let duration = 180.0;
        let saved_start = 90.0;
        let mut transport = Transport::new(duration, saved_start);
        transport.toggle();
        transport.update(105.0, false);
        assert!(transport.playing);

        transport.update(duration, true);

        assert!(!transport.playing);
        assert_eq!(transport.position, saved_start);
        transport.toggle();
        assert!(transport.playing);
        assert_eq!(transport.position, saved_start);
    }

    #[test]
    fn cannot_play_without_a_track() {
        let mut transport = Transport::default();

        transport.toggle();

        assert!(!transport.playing);
        assert_eq!(transport.duration, 0.0);
        assert_eq!(transport.position, 0.0);
    }

    #[test]
    fn invalid_durations_leave_the_transport_empty() {
        let saved_start = 90.0;
        let invalid_durations = [-1.0, 0.0, f64::NAN, f64::INFINITY];

        for duration in invalid_durations {
            let transport = Transport::new(duration, saved_start);

            assert_eq!(transport.duration, 0.0);
            assert_eq!(transport.start, 0.0);
            assert_eq!(transport.position, 0.0);
        }
    }

    #[test]
    fn seeking_outside_the_track_stops_at_the_nearest_boundary() {
        let duration = 180.0;
        let before_start = -5.0;
        let past_end = 190.0;
        let mut transport = Transport::new(duration, 90.0);

        transport.seek(before_start);
        assert_eq!(transport.start, 0.0);
        assert_eq!(transport.position, 0.0);

        transport.seek(past_end);
        assert_eq!(transport.start, duration);
        assert_eq!(transport.position, duration);
    }

    #[test]
    fn non_finite_times_leave_the_current_position_and_start_unchanged() {
        let saved_start = 90.0;
        let current_position = 105.0;
        let invalid_times = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
        let mut transport = Transport::new(180.0, saved_start);
        transport.toggle();
        transport.update(current_position, false);
        assert_eq!(transport.position, current_position);

        for invalid_time in invalid_times {
            transport.seek(invalid_time);
            assert_eq!(transport.start, saved_start);
            assert_eq!(transport.position, current_position);

            transport.update(invalid_time, false);
            assert_eq!(transport.position, current_position);
        }
    }

    #[test]
    fn saved_start_stays_within_the_track() {
        let duration = 180.0;
        let past_end = 190.0;
        let invalid_start = f64::NAN;

        let clamped = Transport::new(duration, past_end);
        assert_eq!(clamped.start, duration);
        assert_eq!(clamped.position, duration);

        let from_beginning = Transport::new(duration, invalid_start);
        assert_eq!(from_beginning.start, 0.0);
        assert_eq!(from_beginning.position, 0.0);
    }

    #[test]
    fn playback_updates_stay_within_the_track_without_moving_the_start() {
        let duration = 180.0;
        let saved_start = 90.0;
        let past_end = 180.01;
        let mut transport = Transport::new(duration, saved_start);
        transport.toggle();

        transport.update(past_end, false);

        assert_eq!(transport.position, duration);
        assert_eq!(transport.start, saved_start);
    }
}
