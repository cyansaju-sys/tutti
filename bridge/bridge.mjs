// Puente entre Tutti (Rust) y Node: una petición JSON por línea de la entrada ({id, method, params})
// y una respuesta por línea ({id, result} o {id, error}). Termina al cerrarse la entrada y no quedar
// peticiones. El modo agente añadirá aquí sus métodos.
import { createInterface } from 'node:readline'
import { history } from './history.mjs'
import { usage } from './usage.mjs'

const methods = { usage, history }
const pending = new Set()

const reply = (message) => process.stdout.write(`${JSON.stringify(message)}\n`)

async function handle(line) {
  let id = null
  try {
    const request = JSON.parse(line)
    id = request.id ?? null
    const method = methods[request.method]
    if (!method) throw new Error(`método desconocido: ${request.method}`)
    reply({ id, result: await method(request.params ?? {}) })
  } catch (error) {
    reply({ id, error: String(error?.message ?? error) })
  }
}

const input = createInterface({ input: process.stdin })
input.on('line', (line) => {
  if (!line.trim()) return
  const task = handle(line).finally(() => pending.delete(task))
  pending.add(task)
})
input.on('close', async () => {
  await Promise.all(pending)
  // El SDK puede dejar algo vivo: se sale en cuanto la salida está escrita.
  process.stdout.write('', () => process.exit(0))
})
