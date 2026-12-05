// Preguntas a `codex app-server` (JSON-RPC por líneas), la interfaz oficial de Codex para sus
// límites y conversaciones; su SDK solo sirve para lanzar turnos. No envía nada al modelo.
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'

const TIMEOUT = 20_000

/** Arranca el servidor, deja que `use` pregunte con `ask(método, params)` y lo cierra. */
export async function withCodex(executable, use) {
  const child = spawn(executable || 'codex', ['app-server'], { stdio: ['pipe', 'pipe', 'ignore'] })
  const waiting = new Map()
  const failAll = (error) => { for (const { fail } of waiting.values()) fail(error); waiting.clear() }
  child.on('error', failAll)
  child.on('exit', () => failAll(new Error('codex terminó')))
  child.stdin.on('error', failAll)
  createInterface({ input: child.stdout }).on('line', (line) => {
    let message
    try { message = JSON.parse(line) } catch { return }
    const request = waiting.get(message.id)
    if (!request) return
    waiting.delete(message.id)
    if (message.error) request.fail(new Error(message.error.message))
    else request.done(message.result)
  })
  let id = 0
  const send = (message) => child.stdin.write(`${JSON.stringify(message)}\n`)
  const ask = (method, params) => new Promise((done, fail) => {
    waiting.set(++id, { done, fail })
    send({ id, method, params })
  })
  const timer = setTimeout(() => { failAll(new Error('timeout')); child.kill() }, TIMEOUT)
  try {
    await ask('initialize', { clientInfo: { name: 'tutti', title: 'Tutti', version: '0.1.0' } })
    send({ method: 'initialized' })
    return await use(ask)
  } finally {
    clearTimeout(timer)
    child.kill()
  }
}

/** Los límites del plan tal como están ahora. */
export const codexPlan = (executable) => withCodex(executable, async (ask) => {
  const { rateLimits } = await ask('account/rateLimits/read')
  return [rateLimits?.primary, rateLimits?.secondary]
    .filter((w) => w && typeof w.usedPercent === 'number' && w.resetsAt)
    .map((w) => ({ minutes: w.windowDurationMins ?? 0, percent: w.usedPercent, resetsAt: w.resetsAt * 1000 }))
})

/** El nombre (o el primer mensaje) de cada conversación, por id. */
export const codexTitles = (executable) => withCodex(executable, async (ask) => {
  // Sin pedirlas todas, deja fuera las lanzadas con `exec` o desde un SDK.
  const sourceKinds = ['cli', 'vscode', 'exec', 'appServer']
  const { data } = await ask('thread/list', { limit: 200, modelProviders: [], sourceKinds })
  return new Map(data.map((thread) => [thread.id, thread.name || thread.preview || '']))
})
