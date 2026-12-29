// Consumo de Claude Code y Codex. Los tokens salen de sus registros locales (solo se leen); los
// límites del plan de Claude los da su SDK, sin enviar ningún mensaje.
import { createReadStream, readdirSync, statSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { codexPlan } from './codex.mjs'

const HOUR = 3_600_000
const WINDOW = 5 * HOUR // la ventana de sesión de Claude

/** Los .jsonl de una carpeta y sus subcarpetas tocados desde `since`. */
export function recent(dir, since, depth) {
  let names = []
  try { names = readdirSync(dir, { withFileTypes: true }) } catch { return [] }
  return names.flatMap((entry) => {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) return depth > 0 ? recent(path, since, depth - 1) : []
    if (!entry.name.endsWith('.jsonl')) return []
    try { return statSync(path).mtimeMs >= since ? [path] : [] } catch { return [] }
  })
}

export async function eachLine(path, wanted, use) {
  try {
    for await (const line of createInterface({ input: createReadStream(path), crlfDelay: Infinity })) {
      if (!line.includes(wanted)) continue
      try { use(JSON.parse(line)) } catch { /* línea a medio escribir */ }
    }
  } catch { /* borrado mientras se leía */ }
}

/** La ventana de 5 h en curso (empieza a la hora en punto del primer mensaje), o null. */
export function currentWindow(entries, now) {
  let block = null
  for (const { ts, tokens } of [...entries].sort((a, b) => a.ts - b.ts)) {
    if (!block || ts >= block.end) {
      const start = Math.floor(ts / HOUR) * HOUR
      block = { start, end: start + WINDOW, tokens: 0 }
    }
    block.tokens += tokens
  }
  return block && now < block.end ? block : null
}

async function claudeWindow(now) {
  // Las respuestas parciales se repiten: vale la última de cada una.
  const messages = new Map()
  for (const path of recent(join(homedir(), '.claude', 'projects'), now - 24 * HOUR, 1)) {
    await eachLine(path, '"usage"', (d) => {
      const u = d.type === 'assistant' && d.message?.usage
      if (!u || !d.timestamp) return
      const tokens = (u.input_tokens ?? 0) + (u.output_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0)
      messages.set(`${d.message.id}|${d.requestId}`, { ts: Date.parse(d.timestamp), tokens })
    })
  }
  return currentWindow(messages.values(), now)
}

async function claudeLimits(executable) {
  let sdk
  try { sdk = await import('@anthropic-ai/claude-agent-sdk') } catch { return { limits: [], error: 'sdk' } }
  // Una consulta que no envía nada, solo para preguntar y cerrar.
  const never = (async function* () { await new Promise(() => undefined) })()
  const query = sdk.query({ prompt: never, options: { settingSources: [], pathToClaudeCodeExecutable: executable || undefined } })
  let timer
  try {
    const email = await query.accountInfo().then((a) => a.email ?? '', () => '')
    const asked = query.usage_EXPERIMENTAL_MAY_CHANGE_DO_NOT_RELY_ON_THIS_API_YET({ skipBehaviors: true })
    const late = new Promise((_, fail) => { timer = setTimeout(() => fail(new Error('timeout')), 20_000) })
    const answer = await Promise.race([asked, late])
    if (!answer.rate_limits_available || !answer.rate_limits) return { limits: [], error: 'login', email }
    const limits = Object.entries(answer.rate_limits).flatMap(([key, v]) =>
      v && v.utilization != null && v.resets_at ? [{ key, percent: Number(v.utilization), resetsAt: Date.parse(v.resets_at) }] : [])
    return { limits, error: limits.length ? '' : 'none', email }
  } catch {
    return { limits: [], error: 'offline' }
  } finally {
    clearTimeout(timer)
    query.close()
  }
}

/** Sin el servidor de Codex: los límites del aviso más reciente de sus registros. */
async function loggedCodexLimits(now) {
  const root = join(process.env.CODEX_HOME || join(homedir(), '.codex'), 'sessions')
  const files = recent(root, now - 31 * 24 * HOUR, 3)
  let latest = { at: 0, windows: [] }
  for (const path of files) {
    await eachLine(path, '"rate_limits"', (d) => {
      const rl = d.payload?.type === 'token_count' && d.payload.rate_limits
      const at = Date.parse(d.timestamp ?? '') || 0
      if (!rl || at < latest.at) return
      const windows = [rl.primary, rl.secondary].filter((w) => w && typeof w.used_percent === 'number' && w.resets_at)
      if (windows.length) latest = { at, windows }
    })
  }
  const limits = latest.windows
    .map((w) => ({ minutes: w.window_minutes ?? 0, percent: w.used_percent, resetsAt: w.resets_at * 1000 }))
    .filter((l) => l.resetsAt > now)
  return { limits, error: files.length ? '' : 'noSessions' }
}

/** Los de ahora; si no se pueden pedir (sin conexión o sin sesión), los últimos registrados. */
async function codexLimits(executable, now) {
  try {
    const limits = await codexPlan(executable)
    if (limits.length) return { limits, error: '' }
  } catch { /* se miran los registros */ }
  return loggedCodexLimits(now)
}

/** El correo de la cuenta de Codex: va en el `id_token` (un JWT) de su `auth.json`; vacío sin sesión
 * o con clave de API. */
export function codexEmail(home = process.env.CODEX_HOME || join(homedir(), '.codex')) {
  try {
    const token = JSON.parse(readFileSync(join(home, 'auth.json'), 'utf8')).tokens?.id_token
    const { email } = JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString('utf8'))
    return typeof email === 'string' ? email : ''
  } catch { return '' }
}

/** `agents`: cuáles consultar; `claude` y `codex`: las rutas de los ejecutables instalados. */
export async function usage({ agents = [], claude, codex } = {}) {
  const now = Date.now()
  const result = {}
  if (agents.includes('claude')) {
    const [window, plan] = await Promise.all([claudeWindow(now), claudeLimits(claude)])
    result.claude = { window, ...plan }
  }
  if (agents.includes('codex')) result.codex = { window: null, email: codexEmail(), ...(await codexLimits(codex, now)) }
  return result
}
