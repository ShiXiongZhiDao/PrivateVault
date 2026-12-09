pub(crate) const SPEED_PRESETS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
pub(crate) const SPEED_MIN: f64 = SPEED_PRESETS[0];
pub(crate) const SPEED_MAX: f64 = SPEED_PRESETS[SPEED_PRESETS.len() - 1];

pub(crate) fn format_speed(speed: f64) -> String {
    if speed.fract().abs() < 0.001 {
        format!("{speed:.1}×")
    } else {
        format!("{}×", format!("{speed:.2}").trim_end_matches('0'))
    }
}

pub(crate) fn speed_command(speed: f64) -> String {
    format!("set speed {speed:.3}")
}
