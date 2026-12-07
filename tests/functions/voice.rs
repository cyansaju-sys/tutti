use super::*;

fn tone(ms: usize, amplitude: f32) -> Vec<f32> {
    (0..RATE as usize * ms / 1000)
        .map(|i| (i as f32 * 0.3).sin() * amplitude)
        .collect()
}

#[test]
fn noise_is_what_whisper_hears_in_silence() {
    assert!(is_noise(""));
    assert!(is_noise(" . "));
    assert!(is_noise("¿...?"));
    assert!(is_noise("[Música]"));
    assert!(is_noise("(silencio)"));
    assert!(!is_noise("hola mundo"));
}

#[test]
fn audio_is_sent_as_base64_of_little_endian_floats() {
    assert_eq!(encode(&[]), "");
    // 1.0f32 = 00 00 80 3F
    assert_eq!(encode(&[1.0]), "AACAPw==");
    assert_eq!(encode(&[0.0, 0.0]), "AAAAAAAAAAA=");
}

#[test]
fn resampler_follows_the_ratio_across_blocks() {
    let mut resampler = Resampler::new(48_000);
    let mut out = Vec::new();
    for _ in 0..10 {
        resampler.process(&vec![0.5; 4800], &mut out);
    }
    // 48 000 muestras a 48 kHz son un segundo: 16 000 a 16 kHz.
    assert!((out.len() as i64 - 16_000).abs() <= 2, "{}", out.len());
    assert!(out[10..].iter().all(|x| (x - 0.5).abs() < 1e-6));
}

#[test]
fn a_pause_closes_the_phrase_and_noise_is_dropped() {
    let mut segmenter = Segmenter::default();
    // Silencio, un ruido corto (se descarta), silencio, una frase de un segundo y la pausa.
    assert!(segmenter.push(&tone(500, 0.0)).is_empty());
    assert!(segmenter.push(&tone(100, 0.5)).is_empty());
    assert!(segmenter.push(&tone(1500, 0.0)).is_empty());
    assert!(segmenter.push(&tone(1000, 0.5)).is_empty());
    let done = segmenter.push(&tone(1500, 0.0));
    assert_eq!(done.len(), 1);
    // La frase trae el bloque anterior al sonido y la pausa que la cerró.
    assert!(done[0].len() >= RATE as usize);
    assert!(segmenter.finish().is_none());
}

#[test]
fn stopping_flushes_what_was_being_said() {
    let mut segmenter = Segmenter::default();
    assert!(segmenter.push(&tone(1000, 0.5)).is_empty());
    assert!(segmenter.finish().is_some());
    assert!(segmenter.finish().is_none());
}

#[test]
fn a_very_long_phrase_is_cut() {
    let mut segmenter = Segmenter::default();
    let done = segmenter.push(&tone(26_000, 0.5));
    assert_eq!(done.len(), 1);
}
