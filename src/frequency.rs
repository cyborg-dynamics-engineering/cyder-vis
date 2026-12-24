//! Estimate receive frequency from elapsed intervals, not a quantized frame count.
use std::collections::VecDeque;

pub fn update(timestamps: &mut VecDeque<u128>, previous_hz: f32, now_us: u128) -> f32 {
    let previous_us = timestamps.back().copied().unwrap_or(now_us);
    if now_us < previous_us {
        timestamps.clear();
        timestamps.push_back(now_us);
        return 0.0;
    }
    timestamps.push_back(now_us);
    // Retain one sample at/before the 100 ms boundary and the following samples.
    // Slow messages retain at least one complete interval as well.
    while timestamps.len() > 2 && now_us - timestamps[1] >= 100_000 {
        timestamps.pop_front();
    }
    let elapsed_us = now_us - timestamps.front().copied().unwrap();
    if elapsed_us == 0 {
        return previous_hz;
    }
    let measured_hz = (timestamps.len() - 1) as f32 * 1e6 / elapsed_us as f32;
    if previous_hz <= 0.0 {
        return measured_hz;
    }
    let alpha = ((now_us - previous_us) as f32 / 1e6).clamp(0.003, 1.0);
    alpha * measured_hz + (1.0 - alpha) * previous_hz
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_cycles_are_unbiased_at_window_boundaries() {
        for period_us in [1_000, 10_000, 50_000, 100_000, 500_000] {
            let mut timestamps = VecDeque::new();
            let mut frequency = update(&mut timestamps, 0.0, 0);
            for frame in 1..=500 {
                frequency = update(&mut timestamps, frequency, frame * period_us);
                assert!((frequency - 1e6 / period_us as f32).abs() < 0.001);
            }
        }
    }

    #[test]
    fn ten_ms_cycle_with_jitter_does_not_jump_in_ten_hz_steps() {
        let mut timestamps = VecDeque::new();
        let mut frequency = update(&mut timestamps, 0.0, 0);
        for frame in 1..=1_000 {
            // +/- 200 us arrival jitter repeatedly moves frames across window edges.
            let jitter = if frame % 2 == 0 { -200 } else { 200 };
            let now = (frame * 10_000 + jitter) as u128;
            frequency = update(&mut timestamps, frequency, now);
            if frame > 100 {
                assert!((frequency - 100.0).abs() < 1.0, "{frequency}");
            }
        }
    }

    #[test]
    fn zero_elapsed_and_clock_reset_are_safe_and_rate_changes_remain_visible() {
        let mut timestamps = VecDeque::new();
        assert_eq!(update(&mut timestamps, 0.0, 100), 0.0);
        assert_eq!(update(&mut timestamps, 0.0, 100), 0.0);
        assert_eq!(update(&mut timestamps, 100.0, 50), 0.0);
        let mut frequency = 100.0;
        timestamps.clear();
        timestamps.push_back(0);
        for frame in 1..=500 {
            frequency = update(&mut timestamps, frequency, frame * 20_000);
        }
        assert!((frequency - 50.0).abs() < 0.01);
    }
}
