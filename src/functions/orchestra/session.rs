//! Lo que el reparto de tareas puede hacer con la terminal de un agente: leer su pantalla, saber si
//! trabaja y escribirle. La comparten el widget de la terminal y los hilos del servidor.

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Lo que sale justo después de teclear es el eco de lo escrito, no trabajo.
const ECHO: Duration = Duration::from_millis(350);
/// Entre pegar el texto y pulsar Enter: algunos agentes ignoran un Enter pegado al texto.
const SUBMIT_DELAY: Duration = Duration::from_millis(500);
/// Segundos que se dan por pasados cuando algo nunca ocurrió.
const NEVER: f64 = 999.0;

/// Cuándo escribió el usuario, cuándo pulsó Enter y cuándo contestó el programa.
#[derive(Default)]
struct Activity {
    input: Option<Instant>,
    submit: Option<Instant>,
    output: Option<Instant>,
}

/// Lo que el programa pide copiar (OSC 52): así copia OpenCode lo que se selecciona dentro.
#[derive(Default)]
pub struct Clipboard(pub Option<String>);

impl vt100::Callbacks for Clipboard {
    fn copy_to_clipboard(&mut self, _: &mut vt100::Screen, _ty: &[u8], data: &[u8]) {
        self.0 = from_base64(data).and_then(|bytes| String::from_utf8(bytes).ok());
    }
}

/// El emulador de una terminal.
pub type Parser = vt100::Parser<Clipboard>;

fn from_base64(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0);
    for &c in data.iter().take_while(|c| **c != b'=') {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    Some(out)
}

#[derive(Clone)]
pub struct Session {
    pub parser: Arc<Mutex<Parser>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    activity: Arc<Mutex<Activity>>,
}

fn seconds_since(at: Option<Instant>) -> f64 {
    at.map_or(NEVER, |t| t.elapsed().as_secs_f64())
}

impl Session {
    pub fn new(parser: Parser, writer: Box<dyn Write + Send>) -> Self {
        Self {
            parser: Arc::new(Mutex::new(parser)),
            writer: Arc::new(Mutex::new(writer)),
            activity: Arc::default(),
        }
    }

    fn write(&self, bytes: &[u8]) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(bytes);
            let _ = w.flush();
        }
    }

    /// Lo que teclea o pega el usuario.
    pub fn type_bytes(&self, bytes: &[u8]) {
        if let Ok(mut a) = self.activity.lock() {
            let now = Instant::now();
            a.input = Some(now);
            // Un pegado con saltos de línea no envía nada.
            if !bytes.starts_with(b"\x1b[200~") && bytes.contains(&b'\r') {
                a.submit = Some(now);
            }
        }
        self.write(bytes);
    }

    /// Avisos del ratón: van al programa sin contar como tecleo.
    pub fn report(&self, bytes: &[u8]) {
        self.write(bytes);
    }

    /// Lo que sacó el programa.
    pub fn received(&self, bytes: &[u8]) {
        if let Ok(mut p) = self.parser.lock() {
            p.process(bytes);
        }
        if let Ok(mut a) = self.activity.lock()
            && a.input.is_none_or(|t| t.elapsed() >= ECHO)
        {
            a.output = Some(Instant::now());
        }
    }

    /// Sacó texto hace menos de `quiet`.
    pub fn busy_within(&self, quiet: Duration) -> bool {
        self.idle_seconds() < quiet.as_secs_f64()
    }

    /// Segundos sin salida del programa: poco = está trabajando.
    pub fn idle_seconds(&self) -> f64 {
        seconds_since(self.activity.lock().ok().and_then(|a| a.output))
    }

    /// Segundos desde que el usuario tecleó algo en el panel.
    pub fn typed_seconds(&self) -> f64 {
        seconds_since(self.activity.lock().ok().and_then(|a| a.input))
    }

    /// El usuario pulsó Enter en el panel después de `since`.
    pub fn submitted_after(&self, since: Instant) -> bool {
        self.activity
            .lock()
            .is_ok_and(|a| a.submit.is_some_and(|t| t > since))
    }

    /// Escribe una instrucción y la envía, como si se pegara y se pulsara Enter. No cuenta como
    /// tecleo del usuario.
    pub fn send_prompt(&self, text: &str) {
        let clean = text.trim().to_owned();
        let bracketed = self
            .parser
            .lock()
            .is_ok_and(|p| p.screen().bracketed_paste());
        let session = self.clone();
        std::thread::spawn(move || {
            if bracketed {
                session.write(format!("\x1b[200~{clean}\x1b[201~").as_bytes());
            } else {
                // Sin pegado entre corchetes cada salto de línea enviaría: va en una sola.
                let line = clean.split_whitespace().collect::<Vec<_>>().join(" ");
                session.write(line.as_bytes());
            }
            std::thread::sleep(SUBMIT_DELAY);
            session.write(b"\r");
        });
    }

    /// Las últimas `lines` líneas (historial y pantalla), sin espacios sobrantes.
    pub fn screen_text(&self, lines: usize) -> String {
        let Ok(mut parser) = self.parser.lock() else {
            return String::new();
        };
        let screen = parser.screen_mut();
        let cols = screen.size().1.get();
        let scrolled = screen.scrollback();
        screen.set_scrollback(usize::MAX);
        let mut offset = screen.scrollback();
        let mut rows: Vec<String> = Vec::new();
        // El historial se lee por páginas: cada desplazamiento enseña las siguientes líneas.
        while offset > 0 {
            screen.set_scrollback(offset);
            let page = usize::from(screen.size().0.get()).min(offset);
            rows.extend(screen.rows(0, cols).take(page));
            offset -= page;
        }
        screen.set_scrollback(0);
        rows.extend(screen.rows(0, cols));
        screen.set_scrollback(scrolled);
        for row in &mut rows {
            row.truncate(row.trim_end().len());
        }
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        rows[rows.len().saturating_sub(lines)..].join("\n")
    }
}

#[cfg(test)]
#[path = "../../../tests/functions/orchestra/session.rs"]
pub mod tests;
