//! Frame <-> millisecond conversion for the Video Seeker.
//!
//! vMix does not report an input's frame rate over HTTP, so the page uses a
//! nominal rate. A frame number is a UI convenience: a mark request seeks to
//! `frame / fps` and vMix applies the mark at the playhead it actually reached.

pub const NOMINAL_FRAME_RATE: f64 = 30.0;

pub fn frame_to_millis(frame: i64, frame_rate: f64) -> i64 {
    if !frame_rate.is_finite() || frame_rate <= 0.0 {
        return 0;
    }
    ((frame as f64 / frame_rate) * 1000.0).round().max(0.0) as i64
}

pub fn millis_to_frame(millis: i64, frame_rate: f64) -> i64 {
    if !frame_rate.is_finite() || frame_rate <= 0.0 {
        return 0;
    }
    ((millis.max(0) as f64 * frame_rate) / 1000.0)
        .round()
        .max(0.0) as i64
}

pub fn clamp_frame(frame: i64, duration_ms: i64, frame_rate: f64) -> i64 {
    let last_frame = millis_to_frame(duration_ms.max(0), frame_rate);
    frame.clamp(0, last_frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_and_millis_round_trip_at_30fps() {
        assert_eq!(frame_to_millis(30, 30.0), 1000);
        assert_eq!(millis_to_frame(1000, 30.0), 30);
    }

    #[test]
    fn clamp_stops_at_the_last_frame() {
        assert_eq!(clamp_frame(9999, 1000, 30.0), 30);
        assert_eq!(clamp_frame(-1, 1000, 30.0), 0);
    }

    #[test]
    fn invalid_frame_rate_is_safe() {
        assert_eq!(frame_to_millis(10, 0.0), 0);
        assert_eq!(millis_to_frame(10, f64::NAN), 0);
    }
}
