// Dictado por voz: Whisper en local. Un Node que sigue vivo (el modelo se carga una sola vez) y habla por líneas JSON.
// Como el puente: una petición por línea, {id, params: {audio: <Float32 mono a 16 kHz en base64>, language}}, y una
// respuesta, {id, result: texto} o {id, error}. Además, eventos {event: {kind: 'progress', percent}} y {event: {kind: 'ready'}}.
import { register } from 'node:module'
import { createInterface } from 'node:readline'

// transformers.js importa `sharp` (imágenes), que trae binarios por plataforma y aquí no hace falta: solo hay audio.
// Se sustituye por uno vacío antes de cargarlo.
register(
  'data:text/javascript,' +
    encodeURIComponent(`
export async function resolve(specifier, context, next) {
  if (specifier === 'sharp') return { url: 'data:text/javascript,export default function sharp() { throw new Error("sin imágenes") }', shortCircuit: true }
  return next(specifier, context)
}`),
)
const { env, pipeline } = await import('@huggingface/transformers')

const MODEL = 'onnx-community/whisper-base'

const post = (message) => process.stdout.write(`${JSON.stringify(message)}\n`)

// El modelo se guarda junto a la configuración de Tutti, no dentro de la carpeta del puente (que puede ser de solo lectura).
if (process.env.TUTTI_MODELS_DIR) env.cacheDir = process.env.TUTTI_MODELS_DIR

let model = null
function load() {
  if (!model) {
    const files = new Map()
    let last = -1
    model = pipeline('automatic-speech-recognition', MODEL, {
      dtype: { encoder_model: 'fp32', decoder_model_merged: 'q8' }, // el encoder pierde mucho si se cuantiza; el decoder no tanto
      progress_callback: (p) => {
        if (p.status !== 'progress' || !p.file || !p.total) return
        files.set(p.file, { loaded: p.loaded ?? 0, total: p.total })
        const all = [...files.values()].reduce((a, f) => ({ loaded: a.loaded + f.loaded, total: a.total + f.total }), { loaded: 0, total: 0 })
        const percent = Math.round((all.loaded / Math.max(1, all.total)) * 100)
        if (percent === last) return
        last = percent
        post({ event: { kind: 'progress', percent } })
      },
    })
    model.then(() => post({ event: { kind: 'ready' } }), () => { model = null }) // sin red: se reintenta la próxima vez
  }
  return model
}

load().catch(() => undefined) // nace al pulsar el micrófono: el modelo se carga mientras se habla

// Las frases llegan seguidas: se pasan a texto de una en una y en orden.
let queue = Promise.resolve()
const input = createInterface({ input: process.stdin })
input.on('line', (line) => {
  if (!line.trim()) return
  queue = queue.then(async () => {
    let id = null
    try {
      const request = JSON.parse(line)
      id = request.id ?? null
      const { audio: encoded, language } = request.params
      const bytes = Buffer.from(encoded, 'base64')
      const audio = new Float32Array(bytes.buffer, bytes.byteOffset, Math.floor(bytes.length / 4))
      const asr = await load()
      const out = await asr(audio, { language, task: 'transcribe', chunk_length_s: 30, stride_length_s: 5 })
      const text = (Array.isArray(out) ? out.map((o) => o.text).join(' ') : out.text).trim()
      post({ id, result: text })
    } catch (error) {
      post({ id, error: String(error?.message ?? error) })
    }
  })
})
input.on('close', () => queue.then(() => process.stdout.write('', () => process.exit(0))))
