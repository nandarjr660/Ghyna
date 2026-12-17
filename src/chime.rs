//! Nada dua ketuk lembut (880 Hz lalu 1318,5 Hz), disintesis tanpa file suara.
//!
//! Diport dari `chime.ts` lama: tiap nada mulai 0,18 dtk setelah nada
//! sebelumnya, gain 0 → 0,18 dalam 20 ms (linear), lalu meluruh eksponensial
//! ke 0,001 pada 0,9 dtk dan berhenti di 0,95 dtk.

pub const SAMPLE_RATE: u32 = 48_000;
pub const NOTE_HZ: [f64; 2] = [880.0, 1318.5];
pub const NOTE_GAP_SECONDS: f64 = 0.18;
pub const NOTE_LENGTH_SECONDS: f64 = 0.95;
pub const TOTAL_SECONDS: f64 = NOTE_GAP_SECONDS + NOTE_LENGTH_SECONDS;
const PEAK_GAIN: f64 = 0.18;
const FLOOR_GAIN: f64 = 0.001;
const RAMP_UP_SECONDS: f64 = 0.02;
const DECAY_SECONDS: f64 = 0.9;

fn envelope(sec: f64) -> f64 {
    if !(0.0..NOTE_LENGTH_SECONDS).contains(&sec) {
        return 0.0;
    }
    if sec < RAMP_UP_SECONDS {
        return PEAK_GAIN * (sec / RAMP_UP_SECONDS);
    }
    if sec < DECAY_SECONDS {
        let t = (sec - RAMP_UP_SECONDS) / (DECAY_SECONDS - RAMP_UP_SECONDS);
        return PEAK_GAIN * (FLOOR_GAIN / PEAK_GAIN).powf(t);
    }
    FLOOR_GAIN
}

/// Sampel mono float (-1..1) untuk diputar lewat WASAPI.
pub fn render(sample_rate: u32) -> Vec<f32> {
    if sample_rate == 0 {
        return Vec::new();
    }
    let total = (TOTAL_SECONDS * sample_rate as f64).round() as usize;
    let mut out = vec![0.0f32; total];
    for (i, &hz) in NOTE_HZ.iter().enumerate() {
        let start = i as f64 * NOTE_GAP_SECONDS;
        for (index, sample) in out.iter_mut().enumerate() {
            let sec = index as f64 / sample_rate as f64 - start;
            let gain = envelope(sec);
            if gain > 0.0 {
                *sample += (std::f64::consts::TAU * hz * sec).sin() as f32 * gain as f32;
            }
        }
    }
    out
}

/// Versi PCM 16-bit mono untuk perangkat yang tidak menerima float.
pub fn render_pcm16(sample_rate: u32) -> Vec<i16> {
    render(sample_rate)
        .into_iter()
        .map(|s| (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_expected_duration_and_is_silent_before_start() {
        let pcm = render(48_000);
        assert_eq!(pcm.len(), 62_880);
        assert_eq!(pcm[0], 0.0);
        assert!(pcm[1].abs() < 0.02);
    }

    #[test]
    fn peaks_near_0_18_then_decays_to_floor() {
        let pcm = render(48_000);
        let peak = pcm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((0.16..=0.19).contains(&peak), "peak {peak}");
        let tail = pcm[pcm.len() - 1].abs();
        assert!(tail <= 0.002, "tail {tail}");
        let later = &pcm[(1.2 * 48_000.0) as usize..(1.28 * 48_000.0) as usize];
        let later_peak = later.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(later_peak < 0.01, "later peak {later_peak}");
    }

    #[test]
    fn second_note_starts_at_0_18_seconds() {
        let pcm = render(48_000);
        let first_only = 880.0f64;
        let at_start = 0.18 * 48_000.0;
        // Tepat di awal nada kedua, nilainya hanya sisa nada pertama.
        let idx = at_start as usize;
        let first_value = (std::f64::consts::TAU * first_only * 0.18).sin() * envelope(0.18);
        assert!((pcm[idx] as f64 - first_value).abs() < 0.002);
        // 20 ms setelahnya amplitudo nadanya naik jelas.
        let start = (0.30 * 48_000.0) as usize;
        let window_peak = pcm[start..start + 480]
            .iter()
            .fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(window_peak > 0.07, "window peak {window_peak}");
    }

    #[test]
    fn pcm16_has_same_length_and_never_clips() {
        let pcm = render_pcm16(44_100);
        assert_eq!(pcm.len(), (TOTAL_SECONDS * 44_100.0).round() as usize);
        assert!(pcm.iter().all(|&s| s > i16::MIN && s < i16::MAX));
        assert!(render(0).is_empty());
    }
}
