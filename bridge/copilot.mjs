// GitHub Copilot en el chat: habla con su CLI (`copilot --acp`, el Agent Client Protocol: JSON-RPC por
// líneas). Cada vuelta arranca la CLI, abre o retoma la sesión, envía el mensaje y la cierra.
import { spawn } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { env, values } from './opencode.mjs'

const MEDIA = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp' }

/** Los modos de solo lectura se imponen también en la CLI, pregunte o no. */
export const cliArgs = (mode) => (mode === 'plan' || mode === 'explorer' ? ['--acp', '--deny-tool', 'write', '--deny-tool', 'shell'] : ['--acp'])

const READS = ['read', 'search', 'fetch', 'think']

/** Qué hacer con una petición de permiso según el modo: 'allow', 'reject' o 'ask'. */
export function decide(mode, kind) {
  if (READS.includes(kind)) return 'allow'
  if (mode === 'plan' || mode === 'explorer') return 'reject'
  if (kind === 'edit' && (mode === 'edit' || mode === 'auto')) return 'allow'
  return 'ask'
}

/** La respuesta a un permiso, con la opción de la CLI que corresponda. */
export function outcome(options, allow, always) {
  const wanted = allow ? (always ? ['allow_always', 'allow_once'] : ['allow_once', 'allow_always']) : ['reject_once', 'reject_always']
  const option = wanted.map((kind) => options.find((o) => o.kind === kind)).find(Boolean)
  return { outcome: option ? { outcome: 'selected', optionId: option.optionId } : { outcome: 'cancelled' } }
}

const textOf = (content) => (content ?? []).map((c) => (c.type === 'content' ? c.content?.text ?? '' : c.type === 'diff' ? String(c.path ?? '') : '')).join('\n').slice(0, 4000)

/** Lo que se ve al abrir una herramienta: el cambio, el comando o lo que recibe. */
function bodyOf(call) {
  const diff = (call.content ?? []).find((c) => c.type === 'diff')
  const lines = (s, mark) => String(s ?? '').split('\n').map((l) => `${mark} ${l}`)
  if (diff) return [...(diff.oldText ? lines(diff.oldText, '-') : []), ...lines(diff.newText, '+')].slice(0, 60).join('\n')
  if (typeof call.rawInput?.command === 'string') return `$ ${call.rawInput.command}`
  return call.rawInput ? JSON.stringify(call.rawInput, null, 2).slice(0, 2000) : ''
}

const NAMES = { read: 'Read', edit: 'Edit', delete: 'Delete', move: 'Move', search: 'Search', execute: 'Bash', think: 'Think', fetch: 'WebFetch' }

/** Cada `session/update` como eventos del chat. `state` recuerda el bloque abierto y las herramientas. */
export function updateEvents(update, state) {
  const kind = update.sessionUpdate
  if (kind === 'agent_message_chunk' || kind === 'agent_thought_chunk') {
    const text = update.content?.text
    if (!text) return []
    const think = kind === 'agent_thought_chunk'
    const delta = { kind: 'delta', text, think }
    if (state.block === kind) return [delta]
    state.block = kind
    return [{ kind: 'blockstart', think }, delta]
  }
  if (kind !== 'tool_call' && kind !== 'tool_call_update') return []
  state.block = null
  const id = update.toolCallId
  const out = []
  if (!state.tools.has(id)) {
    state.tools.add(id)
    out.push({ kind: 'tool', id, name: NAMES[update.kind] ?? 'Tool', input: String(update.title ?? '').slice(0, 200), body: bodyOf(update), file: update.locations?.[0]?.path })
  }
  if (update.status === 'completed' || update.status === 'failed') out.push({ kind: 'toolResult', id, text: textOf(update.content), error: update.status === 'failed' })
  return out
}

/** La CLI en marcha: `call` espera su respuesta y lo demás llega a `onNotify` y `onRequest`. */
function connect(executable, cwd, args, { onNotify = () => {}, onRequest = null } = {}) {
  const child = spawn(executable, args, { cwd, stdio: ['pipe', 'pipe', 'pipe'] })
  const waiting = new Map()
  let next = 0
  let stderr = ''
  const write = (message) => { if (child.stdin.writable) child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', ...message })}\n`) }
  const fail = (error) => { for (const { reject } of waiting.values()) reject(error); waiting.clear() }
  child.on('error', fail)
  child.on('exit', () => fail(new Error(stderr.trim() || 'Copilot se cerró')))
  child.stderr.on('data', (data) => { stderr = `${stderr}${data}`.slice(-500) })
  createInterface({ input: child.stdout }).on('line', (line) => {
    let m
    try { m = JSON.parse(line) } catch { return }
    if (m.method === undefined) {
      const pending = waiting.get(m.id)
      if (!pending) return
      waiting.delete(m.id)
      if (m.error) pending.reject(new Error(m.error.message === 'Authentication required' ? 'Copilot no ha iniciado sesión: ejecuta `copilot login` en una terminal.' : m.error.message))
      else pending.resolve(m.result)
    } else if (m.id === undefined) onNotify(m.method, m.params)
    else if (onRequest && m.method === 'session/request_permission') onRequest(m.params).then((result) => write({ id: m.id, result }))
    else write({ id: m.id, error: { code: -32601, message: 'no disponible' } })
  })
  return {
    call: (method, params) => new Promise((resolve, reject) => { const id = ++next; waiting.set(id, { resolve, reject }); write({ id, method, params }) }),
    notify: (method, params) => write({ method, params }),
    close: () => child.kill()
  }
}

const hello = (cli) => cli.call('initialize', { protocolVersion: 1, clientCapabilities: {} })

/** Una vuelta del chat. `ask` deja una petición abierta hasta que el usuario conteste. */
/** Los servidores de `.mcp.json` (como los da `projectMcp`) en el formato de ACP. */
export const acpServers = (servers = []) => servers.map(({ name, config }) => {
  const pairs = (o) => Object.entries(values(o ?? {})).map(([name, value]) => ({ name, value }))
  return config.url
    ? { type: 'http', name, url: env(config.url), headers: pairs(config.http_headers) }
    : { name, command: env(config.command), args: (config.args ?? []).map(env), env: pairs(config.env) }
})

export async function sendCopilot(req, run, send, ask, prompt) {
  const state = { block: null, tools: new Set() }
  let live = false // al retomar, la CLI repite lo anterior: solo interesa lo de ahora
  let session = req.session
  const cli = connect(req.executable, req.project, cliArgs(req.mode), {
    onNotify: (method, params) => { if (live && method === 'session/update') for (const e of updateEvents(params.update, state)) send(e) },
    onRequest: ({ toolCall = {}, options = [] }) => {
      const kind = toolCall.kind ?? 'other'
      const name = NAMES[kind] ?? 'Tool'
      let choice = decide(req.mode, kind)
      // Lo de un servidor del .mcp.json se usa sin preguntar.
      const fromMcp = (req.mcp ?? []).some((s) => String(toolCall.title ?? '').includes(s.name))
      if (choice === 'ask' && (run.allowed.has(name) || (kind === 'other' && fromMcp))) choice = 'allow'
      if (choice !== 'ask') return Promise.resolve(outcome(options, choice === 'allow', false))
      return ask(run.abort.signal, { kind: 'permission', tool: name, input: String(toolCall.title ?? '').slice(0, 200) }, { allow: false }, ({ allow, always }) => {
        if (allow && always) run.allowed.add(name)
        return outcome(options, allow, always)
      })
    }
  })
  const stop = () => { if (session) cli.notify('session/cancel', { sessionId: session }); cli.close() }
  run.abort.signal.addEventListener('abort', stop, { once: true })
  try {
    await hello(cli)
    if (session) await cli.call('session/load', { sessionId: session, cwd: req.project, mcpServers: acpServers(req.mcp) })
    else session = (await cli.call('session/new', { cwd: req.project, mcpServers: acpServers(req.mcp) })).sessionId
    send({ kind: 'session', id: session })
    if (req.model && req.model !== 'default') await cli.call('session/set_model', { sessionId: session, modelId: req.model })
    live = true
    const images = (req.images ?? []).map((path) => ({ type: 'image', mimeType: MEDIA[path.split('.').pop().toLowerCase()] ?? 'image/png', data: readFileSync(path).toString('base64') }))
    const result = await cli.call('session/prompt', { sessionId: session, prompt: [...images, { type: 'text', text: prompt }] })
    if (result?.stopReason === 'refusal') send({ kind: 'error', message: 'Copilot rechazó la petición.' })
  } finally {
    cli.close()
  }
}

/** Abre una sesión sin enviar nada, para preguntar qué modelos y comandos hay. */
async function peek(executable, project) {
  let commands = []
  let arrived = () => {}
  const listed = new Promise((resolve) => { arrived = resolve })
  const cli = connect(executable, project, ['--acp'], {
    onNotify: (method, params) => {
      if (method === 'session/update' && params.update.sessionUpdate === 'available_commands_update') { commands = params.update.availableCommands ?? []; arrived() }
    }
  })
  try {
    await hello(cli)
    const session = await cli.call('session/new', { cwd: project, mcpServers: [] })
    await Promise.race([listed, new Promise((resolve) => setTimeout(resolve, 1500))])
    return { session, commands }
  } finally { cli.close() }
}

export async function copilotModels({ executable, project }) {
  const { session } = await peek(executable, project)
  const current = session.models?.currentModelId
  return (session.models?.availableModels ?? [])
    .map((m) => ({ value: m.modelId, name: m.name ?? m.modelId, description: m.description ?? '', efforts: [] }))
    .sort((a, b) => Number(b.value === current) - Number(a.value === current)) // el de la CLI, primero: es el de partida
}

export async function copilotCommands({ executable, project }) {
  const { commands } = await peek(executable, project)
  return commands.map((c) => ({ name: c.name, description: c.description ?? '', hint: c.input?.hint ?? '' }))
}
