//! Dictado por voz: escucha el micrófono, corta la voz en frases con cada pausa y se las pasa a Whisper
//! (`bridge/voice.mjs`, en local). Es la lógica de la app anterior (`lib/voice/dictation.ts`).

use std::collections::VecDeque;
use std::ffi::OsString;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, Stream};
use serde_json::json;

use crate::functions::chat::client::Client;
use crate::functions::editor::lsp::Wake;
use crate::functions::system::storage;
use crate::i18n::t;

/// Lo que espera Whisper.
pub const RATE: u32 = 16_000;
/// Muestras por bloque (~128 ms).
const FRAME: usize = 2048;
/// Silencio que cierra una frase.
const PAUSE_MS: f32 = 700.0;
/// Menos que esto es un ruido, no una frase.
const MIN_SPEECH_MS: f32 = 300.0;
/// Una frase muy larga se corta igual (Whisper trabaja con trozos de 30 s).
const MAX_MS: f32 = 25_000.0;
const FRAME_MS: f32 = FRAME as f32 / RATE as f32 * 1000.0;

/// Idiomas del dictado: fijarlo evita que Whisper confunda el idioma en frases cortas.
pub const LANGS: [&str; 2] = ["es", "en"];
const LANG_KEY: &str = "dictation_lang";

/// El idioma guardado; si no hay, el de la interfaz.
pub fn language() -> &'static str {
    let saved = storage::setting(LANG_KEY);
    let saved = saved.as_ref().and_then(|v| v.as_str());
    LANGS
        .iter()
        .find(|l| Some(**l) == saved)
        .copied()
        .unwrap_or(if crate::i18n::english() { "en" } else { "es" })
}

/// Pasa al otro idioma y lo recuerda.
pub fn next_language() -> &'static str {
    let at = LANGS.iter().position(|l| *l == language()).unwrap_or(0);
    let next = LANGS[(at + 1) % LANGS.len()];
    storage::set_setting(LANG_KEY, json!(next));
    next
}

/// Lo que Whisper «oye» en el silencio o el ruido: se descarta.
pub fn is_noise(text: &str) -> bool {
    let text = text.trim();
    let punctuation = |c: char| c.is_whitespace() || ".,…!?¡¿-".contains(c);
    let bracketed = ['[', '(', '（'].iter().any(|o| text.starts_with(*o))
        && [']', ')', '）'].iter().any(|c| text.ends_with(*c));
    text.chars().all(punctuation) || bracketed
}

/// Pasa el audio de cualquier frecuencia a la de Whisper (interpolación lineal).
pub struct Resampler {
    step: f64,
    phase: f64,
    prev: f32,
}

impl Resampler {
    pub fn new(from: u32) -> Self {
        Self {
            step: f64::from(from) / f64::from(RATE),
            phase: 0.0,
            prev: 0.0,
        }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if input.is_empty() {
            return;
        }
        // El bloque con la última muestra del anterior delante.
        let at = |i: usize| if i == 0 { self.prev } else { input[i - 1] };
        let last = input.len() as f64;
        while self.phase < last {
            let i = self.phase as usize;
            let frac = (self.phase - i as f64) as f32;
            out.push(at(i) * (1.0 - frac) + at(i + 1) * frac);
            self.phase += self.step;
        }
        self.phase -= last;
        self.prev = input[input.len() - 1];
    }
}

/// Corta el audio en frases: una frase empieza con el primer sonido y acaba tras una pausa.
pub struct Segmenter {
    /// Ruido de fondo (se ajusta solo).
    floor: f32,
    block: Vec<f32>,
    speech: Vec<f32>,
    /// El bloque anterior al primer sonido, para no comerse el principio de la palabra.
    preroll: Option<Vec<f32>>,
    spoken_ms: f32,
    silent_ms: f32,
}

impl Default for Segmenter {
    fn default() -> Self {
        Self {
            floor: 0.005,
            block: Vec::new(),
            speech: Vec::new(),
            preroll: None,
            spoken_ms: 0.0,
            silent_ms: 0.0,
        }
    }
}

impl Segmenter {
    /// Audio a 16 kHz y mono. Devuelve las frases que se completaron.
    pub fn push(&mut self, samples: &[f32]) -> Vec<Vec<f32>> {
        let mut done = Vec::new();
        self.block.extend_from_slice(samples);
        while self.block.len() >= FRAME {
            let frame: Vec<f32> = self.block.drain(..FRAME).collect();
            if let Some(phrase) = self.frame(frame) {
                done.push(phrase);
            }
        }
        done
    }

    fn frame(&mut self, frame: Vec<f32>) -> Option<Vec<f32>> {
        let rms = (frame.iter().map(|x| x * x).sum::<f32>() / frame.len() as f32).sqrt();
        let loud = rms > f32::max(0.012, self.floor * 3.0);
        if !loud {
            self.floor = self.floor * 0.95 + rms * 0.05;
        }
        if self.speech.is_empty() {
            if loud {
                if let Some(before) = self.preroll.take() {
                    self.speech = before;
                }
                self.speech.extend_from_slice(&frame);
                self.spoken_ms = FRAME_MS;
            } else {
                self.preroll = Some(frame);
            }
            return None;
        }
        self.speech.extend_from_slice(&frame);
        if loud {
            self.spoken_ms += FRAME_MS;
            self.silent_ms = 0.0;
        } else {
            self.silent_ms += FRAME_MS;
        }
        let long = self.speech.len() as f32 / RATE as f32 * 1000.0 >= MAX_MS;
        if self.silent_ms >= PAUSE_MS || long {
            self.preroll = None;
            return self.flush();
        }
        None
    }

    /// Lo que se estaba diciendo, si era una frase y no un ruido.
    pub fn flush(&mut self) -> Option<Vec<f32>> {
        let phrase = std::mem::take(&mut self.speech);
        let spoken = std::mem::take(&mut self.spoken_ms);
        self.silent_ms = 0.0;
        (spoken >= MIN_SPEECH_MS).then_some(phrase)
    }

    /// Al parar: lo que quedara, también el bloque a medias.
    pub fn finish(&mut self) -> Option<Vec<f32>> {
        let rest = std::mem::take(&mut self.block);
        if !self.speech.is_empty() {
            self.speech.extend(rest);
        }
        self.flush()
    }
}

const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// El audio como texto para el puente: muestras `f32` little-endian en base64.
pub fn encode(samples: &[f32]) -> String {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Lo que ocurrió al dictar.
#[derive(Debug, PartialEq)]
pub enum Event {
    /// Una frase ya en texto.
    Text(String),
    Error(String),
}

/// Un dictado en marcha: el micrófono, el segmentador y el Whisper del puente.
#[derive(Default)]
pub struct Dictation {
    stream: Option<Stream>,
    segmenter: Option<Arc<Mutex<Segmenter>>>,
    phrases: Option<Receiver<Vec<f32>>>,
    client: Option<Client>,
    /// Frases enviadas a Whisper que aún no han vuelto.
    waiting: VecDeque<u64>,
    /// Descarga del modelo (solo la primera vez).
    pub percent: Option<u8>,
}

impl Dictation {
    pub fn recording(&self) -> bool {
        self.stream.is_some()
    }

    /// Frases que Whisper aún está pasando a texto.
    pub fn busy(&self) -> usize {
        self.waiting.len()
    }

    /// Hay algo que seguir mirando (se oye, se transcribe o se descarga).
    pub fn active(&self) -> bool {
        self.recording() || self.busy() > 0 || self.percent.is_some()
    }

    /// Empieza a escuchar. El modelo se carga mientras se habla.
    pub fn start(&mut self, wake: &Wake) -> Result<(), String> {
        if self.recording() {
            return Ok(());
        }
        if self.client.is_none() {
            let models: OsString = storage::config_dir()
                .map(|d| d.join("models"))
                .unwrap_or_default()
                .into_os_string();
            self.client = Some(Client::start_script(
                "voice.mjs",
                &[("TUTTI_MODELS_DIR", models.as_os_str())],
                wake.clone(),
            )?);
        }
        let segmenter = Arc::new(Mutex::new(Segmenter::default()));
        let (sender, receiver) = channel();
        let stream = open(segmenter.clone(), sender, wake.clone())?;
        self.stream = Some(stream);
        self.segmenter = Some(segmenter);
        self.phrases = Some(receiver);
        Ok(())
    }

    /// Deja de escuchar y manda lo que quedara.
    pub fn stop(&mut self, language: &str) {
        self.stream = None;
        if let Some(rest) = self
            .segmenter
            .take()
            .and_then(|s| s.lock().ok().and_then(|mut s| s.finish()))
        {
            self.send(&rest, language);
        }
        self.drain(language);
        self.phrases = None;
    }

    fn send(&mut self, audio: &[f32], language: &str) {
        if let Some(client) = &mut self.client {
            let id = client.request(
                "transcribe",
                json!({ "audio": encode(audio), "language": language }),
            );
            self.waiting.push_back(id);
        }
    }

    fn drain(&mut self, language: &str) {
        let mut phrases = Vec::new();
        if let Some(receiver) = &self.phrases {
            while let Ok(phrase) = receiver.try_recv() {
                phrases.push(phrase);
            }
        }
        for phrase in phrases {
            self.send(&phrase, language);
        }
    }

    /// Se llama en cada fotograma mientras `active`: envía las frases nuevas y recoge los textos.
    pub fn poll(&mut self, language: &str) -> Vec<Event> {
        self.drain(language);
        let mut events = Vec::new();
        while let Some(message) = self.client.as_ref().and_then(Client::receive) {
            let Some(message) = message else {
                // El puente se cerró.
                self.client = None;
                self.waiting.clear();
                self.percent = None;
                events.push(Event::Error(t("br.noNode").to_owned()));
                break;
            };
            if let Some(kind) = message["event"]["kind"].as_str() {
                self.percent = match kind {
                    "progress" => message["event"]["percent"]
                        .as_u64()
                        .map(|p| p.min(99) as u8),
                    _ => None,
                };
                continue;
            }
            let Some(id) = message["id"].as_u64() else {
                continue;
            };
            self.waiting.retain(|w| *w != id);
            if let Some(error) = message["error"].as_str() {
                events.push(Event::Error(error.to_owned()));
            } else if let Some(text) = message["result"].as_str() {
                let text = text.trim();
                if !is_noise(text) {
                    events.push(Event::Text(text.to_owned()));
                }
            }
        }
        if !self.recording() && self.waiting.is_empty() {
            // Sin nada pendiente el proceso (y el modelo en memoria) sobran.
            self.client = None;
            self.percent = None;
        }
        events
    }
}

/// Lo que hace falta en la devolución de llamada del micrófono.
struct Tap {
    channels: usize,
    resampler: Resampler,
    mono: Vec<f32>,
    converted: Vec<f32>,
    segmenter: Arc<Mutex<Segmenter>>,
    phrases: Sender<Vec<f32>>,
    wake: Wake,
}

impl Tap {
    /// Audio de cualquier formato, canales y frecuencia: a mono y 16 kHz, y al segmentador.
    fn feed<T: Sample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        self.mono.clear();
        self.mono.extend(data.chunks(self.channels).map(|frame| {
            frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / frame.len() as f32
        }));
        self.converted.clear();
        self.resampler.process(&self.mono, &mut self.converted);
        let Ok(mut segmenter) = self.segmenter.lock() else {
            return;
        };
        let done = segmenter.push(&self.converted);
        if !done.is_empty() {
            for phrase in done {
                let _ = self.phrases.send(phrase);
            }
            (self.wake)();
        }
    }
}

/// Abre el micrófono y lo conecta al segmentador.
fn open(
    segmenter: Arc<Mutex<Segmenter>>,
    phrases: Sender<Vec<f32>>,
    wake: Wake,
) -> Result<Stream, String> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or_else(|| t("chat.micNone").to_owned())?;
    let supported = device.default_input_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config = supported.config();
    let mut tap = Tap {
        channels: usize::from(supported.channels()).max(1),
        resampler: Resampler::new(supported.sample_rate()),
        mono: Vec::new(),
        converted: Vec::new(),
        segmenter,
        phrases,
        wake,
    };
    let error = |_| {};
    macro_rules! stream {
        ($t:ty) => {
            device.build_input_stream(
                config,
                move |data: &[$t], _: &_| tap.feed(data),
                error,
                None,
            )
        };
    }
    let stream = match format {
        SampleFormat::F32 => stream!(f32),
        SampleFormat::I16 => stream!(i16),
        SampleFormat::I32 => stream!(i32),
        SampleFormat::U16 => stream!(u16),
        other => return Err(format!("{other}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

#[cfg(test)]
#[path = "../../../tests/functions/system/voice.rs"]
mod tests;
