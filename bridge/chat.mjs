// El chat del modo agente con Claude y Codex. Cada envío es una «vuelta» con su número (`run`): lo que
// pasa se cuenta con líneas de evento que lo llevan, y las respuestas del usuario vuelven con él.
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { copilotCommands, copilotModels, sendCopilot } from './copilot.mjs'
import { withoutPrompt } from './history.mjs'
import { opencodeCommands, opencodeMcp, opencodeModels, sendOpencode } from './opencode.mjs'

const runs = new Map()
let nextAsk = 1

/** Cada modo del chat en lo que entiende Claude. «explorer» es solo lectura. */
const MODES = {
  manual: { permissionMode: 'default' },
  edit: { permissionMode: 'acceptEdits' },
  plan: { permissionMode: 'plan' },
  explorer: { permissionMode: 'default', disallowedTools: ['Edit', 'MultiEdit', 'Write', 'NotebookEdit', 'Bash'] },
  auto: { permissionMode: 'auto' }
}

/** Codex no pregunta permisos: el modo solo limita lo que puede tocar. */
export const SANDBOX = { manual: 'workspace-write', edit: 'workspace-write', plan: 'read-only', explorer: 'read-only', auto: 'workspace-write' }

const readText = (file) => { try { return readFileSync(file, 'utf8') } catch { return '' } }

/** Resumen corto de lo que hace una herramienta. */
export function summarize(input) {
  const v = input.file_path ?? input.path ?? input.command ?? input.pattern ?? input.url ?? input.description ?? input.query
  return typeof v === 'string' ? v.slice(0, 200) : ''
}

/** El plan que Claude presenta al salir del modo plan: en el input o en `~/.claude/plans/*.md`. */
export function planText(input, home = homedir()) {
  if (typeof input.plan === 'string' && input.plan.trim()) return input.plan.trim()
  const named = [input.planFilePath, input.plan_file_path, input.planFile].find((v) => typeof v === 'string')
  try {
    if (named) return readFileSync(named, 'utf8').trim()
    const dir = join(home, '.claude', 'plans')
    const latest = readdirSync(dir).filter((f) => f.endsWith('.md')).map((f) => ({ f, at: statSync(join(dir, f)).mtimeMs })).sort((a, b) => b.at - a.at)[0]
    return latest && Date.now() - latest.at < 30 * 60_000 ? readFileSync(join(dir, latest.f), 'utf8').trim() : ''
  } catch { return '' }
}

/** Lo que se ve al abrir una herramienta: el cambio, lo que escribe, el comando… */
export function bodyOf(name, input) {
  const lines = (s, mark) => String(s ?? '').split('\n').map((l) => `${mark} ${l}`)
  const clip = (l) => l.slice(0, 60).join('\n') + (l.length > 60 ? `\n… (${l.length - 60})` : '')
  if (name === 'Edit') return clip([...lines(input.old_string, '-'), ...lines(input.new_string, '+')])
  if (name === 'MultiEdit' && Array.isArray(input.edits)) return clip(input.edits.flatMap((e) => [...lines(e.old_string, '-'), ...lines(e.new_string, '+')]))
  if (name === 'Write') return clip(lines(input.content, '+'))
  if (name === 'Bash') return `$ ${String(input.command ?? '')}`
  if (name === 'ExitPlanMode') return planText(input)
  return JSON.stringify(input, null, 2).slice(0, 2000)
}

const toolOf = (block) => {
  const input = block.input ?? {}
  return {
    name: block.name, input: summarize(input), body: bodyOf(block.name, input),
    file: typeof input.file_path === 'string' ? input.file_path : undefined,
    sub: typeof input.subagent_type === 'string' ? input.subagent_type : undefined
  }
}

const blocksOf = (content) => (Array.isArray(content) ? content.filter((b) => b && typeof b === 'object') : [])
const resultText = (content) => (typeof content === 'string' ? content : blocksOf(content).map((b) => (b.type === 'text' ? String(b.text ?? '') : '')).join('\n')).slice(0, 4000)

/** `.agents` si existe y, si no, `.tutti`. */
const tuttiName = (project) => (existsSync(join(project, '.agents')) ? '.agents' : '.tutti')
const tuttiDir = (project) => join(project, tuttiName(project))

/** Los formatos de lo que Tutti guarda en su carpeta (`.agents/` si existe, si no `.tutti/`). */
const formats = (dir) => `Formatos de lo que se guarda en ${dir}/ (síguelos cuando se te pida crear algo así):

- Hook (${dir}/hooks/<nombre-corto>.json), formato de Kiro: { "version": "v1", "hooks": [{ "name", "description", "trigger", "matcher", "action": { "type": "command" | "agent", "command" | "prompt" }, "timeout", "enabled" }] }. Eventos: PostFileSave (el único que ejecuta Tutti), PreToolUse, PostToolUse, Stop; "matcher" es una expresión regular sobre la ruta del archivo. Un hook nuevo se guarda con "enabled": false hasta que el usuario lo apruebe.
- Spec (${dir}/specs/<nombre>/): requirements.md (una introducción y requisitos numerados; cada uno como historia de usuario «Como <rol>, quiero <objetivo>, para <beneficio>» con criterios «CUANDO <evento> ENTONCES el sistema DEBERÁ <comportamiento>»), design.md (visión general, arquitectura y componentes, modelos de datos, manejo de errores y estrategia de pruebas) y tasks.md (casillas «- [ ]» pequeñas, agrupadas por sección, cada una con los requisitos que cubre; se marcan «- [x]» al terminarlas). Al planificar una spec no se escribe código de la aplicación.`

/** La carpeta de configuración de Tutti (la misma que usa la app). */
const configDir = () => process.env.TUTTI_CONFIG_DIR || join(process.env.XDG_CONFIG_HOME || join(homedir(), '.config'), 'tutti')

/** Lo que entra completo del steering (≈3.000 tokens), como en la app. */
const STEERING_CHARS = 12000

/** El steering del proyecto (`.tutti/steering` o `.agents/steering`) y el global, entregado a los agentes:
 * lo «siempre» va entero hasta el tope y el resto se lista con su ruta. */
export function steeringPrompt(project) {
  const read = (dir, global) => {
    try {
      return readdirSync(dir).filter((f) => /\.md$/i.test(f)).sort().map((f) => {
        const file = join(dir, f)
        const raw = readText(file)
        const front = head(raw)
        const value = (key) => (new RegExp(`^${key}:\\s*(.+)$`, 'm').exec(front)?.[1] ?? '').replace(/^["']|["']$/g, '').trim()
        return { base: f, file, global, inclusion: value('inclusion') || 'always', description: value('description'), body: withoutHead(raw).trim() }
      })
    } catch { return [] }
  }
  const own = read(join(tuttiDir(project), 'steering'), false)
  const docs = [...own, ...read(join(configDir(), 'steering'), true).filter((g) => !own.some((o) => o.base === g.base))]
  let used = 0
  const full = []
  const listed = []
  for (const doc of [...docs.filter((d) => d.inclusion === 'always'), ...docs.filter((d) => d.inclusion !== 'always')]) {
    if (doc.inclusion === 'always' && doc.body && used + doc.body.length <= STEERING_CHARS) {
      used += doc.body.length
      full.push(`### ${doc.base}\n\n${doc.body}`)
    } else if (doc.body || doc.inclusion !== 'always') {
      const where = doc.global ? doc.file : doc.file.replace(`${project}/`, '')
      listed.push(`- ${doc.base}${doc.description ? `: ${doc.description}` : ''} (${where}, ${doc.inclusion})`)
    }
  }
  const out = []
  if (full.length) out.push(`Guías del proyecto (steering), síguelas:\n\n${full.join('\n\n')}`)
  if (listed.length) out.push(`Otras guías, léelas cuando apliquen a lo que haces:\n${listed.join('\n')}`)
  return out.join('\n\n')
}

export function tuttiPrompt(project) {
  const steering = steeringPrompt(project)
  const terminal = `El terminal ya está en la carpeta del proyecto (${project}) y ahí se queda entre comandos. No empieces los comandos con «cd» ni con rutas absolutas del proyecto: usa rutas relativas. Haz «cd» solo si de verdad necesitas otra carpeta.`
  const base = existsSync(tuttiDir(project)) ? `${formats(tuttiName(project))}\n\n${terminal}` : terminal
  return steering ? `${steering}\n\n${base}` : base
}

/** Claude Code solo conoce CLAUDE.md: el AGENTS.md se le pasa en el prompt. */
function agentsMd(project) {
  const text = readText(join(project, 'AGENTS.md')).trim()
  return text ? `Instrucciones del proyecto (AGENTS.md):\n\n${text}\n\n` : ''
}

/** Los ajustes del proyecto en `<.tutti|.agents>/settings.json`. */
export function projectSettings(project) {
  const file = join(tuttiDir(project), 'settings.json')
  if (!existsSync(file)) return { settings: undefined, error: '' }
  try {
    const data = JSON.parse(readFileSync(file, 'utf8'))
    if (data && typeof data === 'object' && !Array.isArray(data)) return { settings: data, error: '' }
    return { settings: undefined, error: `${file}: debe ser un objeto JSON` }
  } catch (e) { return { settings: undefined, error: `${file}: ${e.message}` } }
}

/** El progreso de un subagente (los mensajes `task_*`), o null. */
export function taskEvent(msg) {
  const id = msg.tool_use_id
  if (msg.type !== 'system' || typeof id !== 'string') return null
  const stats = { tools: msg.usage?.tool_uses, tokens: msg.usage?.total_tokens, ms: msg.usage?.duration_ms }
  if (msg.subtype === 'task_started') return { kind: 'task', id, status: 'running' }
  if (msg.subtype === 'task_progress') return { kind: 'task', id, status: 'running', ...stats, last: msg.last_tool_name }
  if (msg.subtype === 'task_notification' && ['completed', 'failed', 'stopped'].includes(msg.status)) return { kind: 'task', id, status: msg.status, ...stats }
  return null
}

const MEDIA = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp' }

/** Una imagen del equipo como bloque para Claude. */
function imageBlock(path) {
  const media = MEDIA[path.split('.').pop().toLowerCase()] ?? 'image/png'
  return { type: 'image', source: { type: 'base64', media_type: media, data: readFileSync(path).toString('base64') } }
}

/** `/init` crea el AGENTS.md, que leen los dos agentes (el de Claude Code crearía un CLAUDE.md). */
const INIT_PROMPT = 'Create an AGENTS.md file in the root of this repository: a concise contributor guide for agents and people. Cover the project structure and where things live, how to build, test and run it, coding style and naming conventions, how to write commits and pull requests, and anything non-obvious a newcomer should know. Base it on the real files and scripts of this repository, keep it short and specific, and do not invent commands that do not exist. If an AGENTS.md already exists, improve it instead of replacing it. Do not create a CLAUDE.md.'

const REVIEW_PROMPT = 'Review the current uncommitted changes in this repository (staged, unstaged and untracked files; use git status and git diff). Do not modify anything. Report prioritized, actionable findings: bugs and risky logic first, then missing tests or edge cases, then smaller cleanups. For each one say the file and line, what is wrong and a concrete fix. If everything looks fine, say so.'

const extra = (text, more) => (more?.trim() ? `${text}\n\n${more.trim()}` : text)

export function expandInit(text) {
  const m = /^\/init(?:\s+([\s\S]*))?$/.exec(text.trim())
  return m ? extra(INIT_PROMPT, m[1]) : text
}

const withoutHead = (text) => text.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/, '')
const head = (text) => /^---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? ''

/** Los prompts propios de Codex (`~/.codex/prompts/*.md`): se invocan como `/prompts:nombre`. */
export function codexPrompts() {
  const dir = join(codexHome(), 'prompts')
  try {
    return readdirSync(dir).filter((f) => /\.md$/i.test(f)).sort().map((f) => {
      const front = head(readText(join(dir, f)))
      const value = (key) => (new RegExp(`^${key}:\\s*(.+)$`, 'm').exec(front)?.[1] ?? '').replace(/^["']|["']$/g, '').trim()
      return { name: f.replace(/\.md$/i, ''), description: value('description'), hint: value('argument-hint'), file: join(dir, f) }
    })
  } catch { return [] }
}

/** Los «/» que Codex no ejecuta por el SDK se cambian por su prompt. */
export function expandPrompt(text) {
  if (/^\/init(\s|$)/.test(text.trim())) return expandInit(text)
  const review = /^\/review(?:\s+([\s\S]*))?$/.exec(text.trim())
  if (review) return extra(REVIEW_PROMPT, review[1])
  const m = /^\/prompts:(\S+)(?:\s+([\s\S]*))?$/.exec(text.trim())
  const prompt = m && codexPrompts().find((p) => p.name === m[1])
  if (!prompt) return text
  const args = (m[2] ?? '').trim()
  const parts = args ? args.split(/\s+/) : []
  return withoutHead(readText(prompt.file)).replace(/\$ARGUMENTS/g, args).replace(/\$([1-9])/g, (_, n) => parts[Number(n) - 1] ?? '').trim() || text
}

/** Deja una pregunta abierta hasta que se conteste o se detenga la vuelta. */
const asker = (run, send) => (signal, event, fallback, settle) => new Promise((resolve) => {
  const id = String(nextAsk++)
  const answer = (value) => { if (run.asks.delete(id)) resolve(settle(value)) }
  run.asks.set(id, answer)
  signal.addEventListener('abort', () => answer(fallback), { once: true })
  send({ ...event, id })
})

async function sendClaude(req, run, send) {
  const { query } = await import('@anthropic-ai/claude-agent-sdk')
  let finish = () => undefined
  const finished = new Promise((resolve) => { finish = resolve })
  // Con permisos por herramienta hace falta entrada en streaming: se mantiene abierta hasta el resultado.
  const prompt = (async function* () {
    const images = (req.images ?? []).map(imageBlock)
    const text = expandInit(req.text)
    yield { type: 'user', message: { role: 'user', content: images.length ? [...images, { type: 'text', text: text || ' ' }] : text }, parent_tool_use_id: null }
    await finished
  })()

  const ask = asker(run, send)
  const mcpAllowed = projectMcp(req.project).map((s) => s.name)

  const mode = MODES[req.mode] ?? MODES.manual
  const own = projectSettings(req.project)
  if (own.error) send({ kind: 'error', message: own.error })
  const options = {
    cwd: req.project,
    settingSources: ['user', 'project', 'local'],
    systemPrompt: { type: 'preset', preset: 'claude_code', append: `${agentsMd(req.project)}${tuttiPrompt(req.project)}` },
    abortController: run.abort,
    pathToClaudeCodeExecutable: req.executable,
    permissionMode: mode.permissionMode,
    disallowedTools: mode.disallowedTools,
    model: req.model && req.model !== 'default' ? req.model : undefined,
    effort: req.effort || undefined,
    thinking: req.thinking ? { type: 'adaptive', display: 'summarized' } : undefined,
    includePartialMessages: true,
    // Al acabar el turno llega un posible mensaje siguiente (cuesta una llamada extra).
    promptSuggestions: !!req.suggestions,
    // Los servidores del .mcp.json se usan sin pedir confirmación.
    settings: { enableAllProjectMcpServers: true, ...own.settings },
    resume: req.session ?? undefined,
    canUseTool: (tool, input, { signal }) => {
      if (tool === 'AskUserQuestion' && Array.isArray(input.questions)) {
        return ask(signal, { kind: 'question', questions: input.questions }, null, (answers) => answers
          ? { behavior: 'allow', updatedInput: { ...input, answers } }
          : { behavior: 'deny', message: 'El usuario no respondió la pregunta.' })
      }
      if (tool === 'ExitPlanMode') {
        return ask(signal, { kind: 'plan', plan: planText(input) }, { decision: 'revise' }, (d) => {
          if (d.decision === 'revise') return { behavior: 'deny', message: d.feedback?.trim() ? `El usuario quiere cambios en el plan: ${d.feedback.trim()}` : 'El usuario quiere seguir planeando: no lo apruebes todavía.' }
          const updatedPermissions = d.decision === 'approve-edits' ? [{ type: 'setMode', mode: 'acceptEdits', destination: 'session' }] : undefined
          return { behavior: 'allow', updatedInput: input, ...(updatedPermissions ? { updatedPermissions } : {}) }
        })
      }
      if (run.allowed.has(tool) || mcpAllowed.some((n) => tool.startsWith(`mcp__${n}__`))) return Promise.resolve({ behavior: 'allow', updatedInput: input })
      return ask(signal, { kind: 'permission', tool, input: summarize(input) }, { allow: false }, ({ allow, always }) => {
        if (allow && always) run.allowed.add(tool)
        return allow ? { behavior: 'allow', updatedInput: input } : { behavior: 'deny', message: 'El usuario rechazó esta acción.' }
      })
    }
  }

  try {
    let session = ''
    for await (const msg of query({ prompt, options })) {
      if (msg.session_id && msg.session_id !== session) { session = msg.session_id; send({ kind: 'session', id: session }) }
      if (msg.type === 'stream_event') {
        if (msg.parent_tool_use_id) continue // lo de un subagente llega completo, dentro de su bloque
        const ev = msg.event
        if (ev.type === 'content_block_start' && ev.content_block.type === 'text') send({ kind: 'blockstart' })
        else if (ev.type === 'content_block_start' && ev.content_block.type === 'thinking') send({ kind: 'blockstart', think: true })
        else if (ev.type === 'content_block_delta' && ev.delta.type === 'text_delta') send({ kind: 'delta', text: ev.delta.text })
        else if (ev.type === 'content_block_delta' && ev.delta.type === 'thinking_delta') send({ kind: 'delta', text: ev.delta.thinking, think: true })
      } else if (msg.type === 'system') {
        const task = taskEvent(msg)
        if (task) send(task)
      } else if (msg.type === 'assistant') {
        const parent = msg.parent_tool_use_id ?? undefined
        for (const block of msg.message.content) {
          if (block.type === 'text' && block.text.trim()) send({ kind: 'text', text: block.text, parent })
          else if (block.type === 'thinking' && block.thinking.trim()) send({ kind: 'thinking', text: block.thinking, parent })
          else if (block.type === 'tool_use') send({ kind: 'tool', id: block.id, parent, ...toolOf(block) })
        }
      } else if (msg.type === 'user') {
        for (const b of blocksOf(msg.message?.content)) {
          if (b.type === 'tool_result' && b.tool_use_id) send({ kind: 'toolResult', id: b.tool_use_id, text: resultText(b.content), error: !!b.is_error })
        }
      } else if (msg.type === 'prompt_suggestion') {
        if (msg.suggestion.trim()) send({ kind: 'suggestion', text: msg.suggestion.trim() })
      } else if (msg.type === 'result') {
        const u = msg.usage ?? {}
        send({ kind: 'usage', cost: msg.total_cost_usd ?? 0, input: u.input_tokens ?? 0, output: u.output_tokens ?? 0, cacheRead: u.cache_read_input_tokens ?? 0, cacheWrite: u.cache_creation_input_tokens ?? 0 })
        if (msg.is_error) send({ kind: 'error', message: typeof msg.result === 'string' ? msg.result : 'error' })
        finish()
      }
    }
  } finally {
    finish()
  }
}

const codexHome = () => process.env.CODEX_HOME || join(homedir(), '.codex')

/** Los servidores de un objeto `mcpServers` (el de `.mcp.json` o el de `~/.claude.json`), en el formato de Codex. */
function mcpServers(servers, scope) {
  const strings = (o) => Object.fromEntries(Object.entries(o && typeof o === 'object' ? o : {}).filter(([, v]) => typeof v === 'string'))
  return Object.entries(servers && typeof servers === 'object' ? servers : {}).flatMap(([name, s]) => {
    if (!/^[\w-]+$/.test(name) || !s || typeof s !== 'object' || s.disabled) return []
    if (typeof s.url === 'string' && s.url) {
      const headers = strings(s.headers)
      return [{ name, scope, config: { url: s.url, ...(Object.keys(headers).length ? { http_headers: headers } : {}) } }]
    }
    if (typeof s.command === 'string' && s.command) {
      const env = strings(s.env)
      const args = Array.isArray(s.args) ? s.args.filter((a) => typeof a === 'string') : undefined
      return [{ name, scope, config: { command: s.command, ...(args ? { args } : {}), ...(Object.keys(env).length ? { env } : {}) } }]
    }
    return []
  })
}

const readJson = (file) => { try { return JSON.parse(readText(file)) } catch { return {} } }

/**
 * Los servidores MCP del proyecto, en el formato de Codex: los del `.mcp.json` y, como hace Claude
 * Code, los que tiene el usuario en `~/.claude.json` (globales y de esta carpeta). Si un nombre se
 * repite gana el del proyecto, luego el de la carpeta y por último el global.
 */
export function projectMcp(project) {
  const claude = readJson(join(homedir(), '.claude.json'))
  const byName = new Map()
  // `scope` es el de la lista de Tutti: «global» (todos los proyectos), «project» (esta carpeta) y «shared» (.mcp.json).
  const sources = [[claude.mcpServers, 'global'], [claude.projects?.[project]?.mcpServers, 'project'], [readJson(join(project, '.mcp.json')).mcpServers, 'shared']]
  for (const [servers, scope] of sources) {
    for (const server of mcpServers(servers, scope)) byName.set(server.name, server)
  }
  return [...byName.values()]
}

/** Los nombres de los servidores MCP de `config.toml` (usuario y proyecto). */
function configuredMcp(project) {
  const names = new Set()
  for (const file of [join(codexHome(), 'config.toml'), join(project, '.codex', 'config.toml')]) {
    for (const match of readText(file).matchAll(/^\s*\[mcp_servers\.(?:"([^"]+)"|([^.\s\]]+))\]/gm)) names.add(match[1] ?? match[2])
  }
  return [...names]
}

/** Una herramienta de Codex como evento; null si el elemento no es una herramienta. */
export function codexTool(item) {
  const tool = (name, input, body, file) => ({ kind: 'tool', id: item.id, name, input, body, file })
  switch (item.type) {
    case 'command_execution': return tool('Bash', item.command.slice(0, 200), `$ ${item.command}`)
    case 'file_change': return tool('Edit', item.changes.map((c) => c.path).join(', ').slice(0, 200), item.changes.map((c) => `${c.kind === 'add' ? '+' : c.kind === 'delete' ? '-' : '~'} ${c.path}`).join('\n'), item.changes[0]?.path)
    case 'mcp_tool_call': return tool(`${item.server}:${item.tool}`, '', JSON.stringify(item.arguments ?? {}, null, 2).slice(0, 2000))
    case 'web_search': return tool('WebSearch', item.query, item.query)
    case 'todo_list': return tool('TodoWrite', `${item.items.filter((i) => i.completed).length}/${item.items.length}`, item.items.map((i) => `${i.completed ? '[x]' : '[ ]'} ${i.text}`).join('\n'))
    default: return null
  }
}

function codexResult(item) {
  const result = (text, error) => ({ kind: 'toolResult', id: item.id, text, error })
  if (item.type === 'command_execution') return result(item.aggregated_output.slice(-4000), item.status === 'failed' || (item.exit_code ?? 0) !== 0)
  if (item.type === 'file_change') return result(item.status, item.status === 'failed')
  if (item.type === 'mcp_tool_call') {
    const text = item.error?.message ?? (item.result?.content ?? []).map((b) => (typeof b.text === 'string' ? b.text : '')).join('\n')
    return result(text.slice(0, 4000), item.status === 'failed')
  }
  return result('', false)
}

/** Cada evento del hilo de Codex como eventos del chat. */
export function threadEvents(ev, seen) {
  if (ev.type === 'thread.started') return [{ kind: 'session', id: ev.thread_id }]
  if (ev.type === 'turn.completed') return [{ kind: 'usage', cost: 0, input: ev.usage.input_tokens, output: ev.usage.output_tokens, cacheRead: ev.usage.cached_input_tokens, cacheWrite: ev.usage.cache_write_input_tokens ?? 0 }]
  if (ev.type === 'turn.failed') return [{ kind: 'error', message: ev.error.message }]
  if (ev.type === 'error') return [{ kind: 'error', message: ev.message }]
  if (ev.type !== 'item.started' && ev.type !== 'item.completed') return []
  const item = ev.item
  const done = ev.type === 'item.completed'
  if (done && item.type === 'agent_message') return item.text.trim() ? [{ kind: 'text', text: item.text }] : []
  if (done && item.type === 'reasoning') return item.text.trim() ? [{ kind: 'thinking', text: item.text }] : []
  if (done && item.type === 'error') return [{ kind: 'error', message: item.message }]
  const tool = codexTool(item)
  if (!tool) return []
  const out = []
  if (!seen.has(item.id)) { seen.add(item.id); out.push(tool) }
  if (done) out.push(codexResult(item))
  return out
}

async function sendCodex(req, run, send) {
  const { Codex } = await import('@openai/codex-sdk')
  const sandbox = SANDBOX[req.mode] ?? 'read-only'
  // El SDK no puede preguntar: los servidores configurados se aprueban salvo en solo lectura.
  const approve = sandbox === 'read-only' ? {} : { default_tools_approval_mode: 'approve' }
  const codex = new Codex({
    codexPathOverride: req.executable,
    config: { mcp_servers: {
      ...Object.fromEntries(configuredMcp(req.project).map((name) => [name, { ...approve }])),
      ...Object.fromEntries(projectMcp(req.project).map((s) => [s.name, { ...s.config, ...approve }]))
    } }
  })
  const options = {
    model: req.model && req.model !== 'default' ? req.model : undefined,
    workingDirectory: req.project,
    skipGitRepoCheck: true,
    sandboxMode: sandbox,
    approvalPolicy: 'never',
    modelReasoningEffort: req.effort || undefined,
    webSearchMode: 'live'
  }
  const thread = req.session ? codex.resumeThread(req.session, options) : codex.startThread(options)
  // Codex no tiene prompt de sistema: al empezar se le explica delante del mensaje.
  const expanded = expandPrompt(req.text)
  const text = req.session ? expanded : `${tuttiPrompt(req.project)}\n\n---\n\n${expanded}`
  const images = (req.images ?? []).map((path) => ({ type: 'local_image', path }))
  const input = images.length ? [{ type: 'text', text: text || ' ' }, ...images] : text
  const { events } = await thread.runStreamed(input, { signal: run.abort.signal })
  const seen = new Set()
  for await (const ev of events) for (const e of threadEvents(ev, seen)) send(e)
}

/** Empieza una vuelta y contesta enseguida: lo demás llega como eventos, hasta `done`. */
export function chatSend(req, emit) {
  const run = { abort: new AbortController(), asks: new Map(), allowed: new Set(req.allow ?? []) }
  runs.set(req.run, run)
  const send = (event) => emit({ ...event, run: req.run })
  // Copilot y OpenCode leen el AGENTS.md por sí mismos: al empezar solo se les explica lo de Tutti.
  const own = { copilot: sendCopilot, opencode: sendOpencode }[req.agent]
  const work = own
    // OpenCode no lee los ajustes de `.tutti`, y ni él ni Copilot el `.mcp.json`: van con la petición.
    ? () => own(req.agent === 'opencode' ? { ...req, settings: projectSettings(req.project), mcp: projectMcp(req.project) } : { ...req, mcp: projectMcp(req.project) }, run, send, asker(run, send), req.session ? expandInit(req.text) : `${tuttiPrompt(req.project)}\n\n---\n\n${expandInit(req.text)}`)
    : () => (req.agent === 'codex' ? sendCodex : sendClaude)(req, run, send)
  work()
    .catch((e) => { if (!run.abort.signal.aborted) send({ kind: 'error', message: String(e?.message ?? e) }) })
    .finally(() => { runs.delete(req.run); send({ kind: 'done' }) })
  return {}
}

export function chatCancel({ run }) { runs.get(run)?.abort.abort(); return {} }

export function chatCancelAll() {
  for (const run of runs.values()) run.abort.abort()
  for (const abort of asides.values()) abort.abort()
}

const asides = new Map()
const ASIDE = 'Esta es una pregunta al margen (/btw) mientras trabajas en otra cosa: responde breve y directo con lo que ya sabes de la conversación. No uses herramientas ni cambies nada.'

/** Las opciones de «/btw»: sin herramientas y sobre una copia de la sesión que no se guarda. */
export const asideOptions = ({ project, session, model, executable }, abortController) => ({
  cwd: project,
  settingSources: ['user', 'project', 'local'],
  systemPrompt: { type: 'preset', preset: 'claude_code', append: ASIDE },
  abortController,
  pathToClaudeCodeExecutable: executable,
  model: model && model !== 'default' ? model : undefined,
  tools: [],
  maxTurns: 1,
  includePartialMessages: true,
  resume: session ?? undefined,
  forkSession: !!session,
  persistSession: false
})

async function aside(req, abort, send) {
  const { query } = await import('@anthropic-ai/claude-agent-sdk')
  for await (const msg of query({ prompt: req.question, options: asideOptions(req, abort) })) {
    if (msg.type === 'stream_event') {
      const ev = msg.event
      if (!msg.parent_tool_use_id && ev.type === 'content_block_delta' && ev.delta.type === 'text_delta') send({ text: ev.delta.text })
    } else if (msg.type === 'result' && msg.is_error) send({ error: typeof msg.result === 'string' ? msg.result : 'error' })
  }
}

/** Una pregunta al margen: contesta enseguida y la respuesta llega a trozos como eventos `btw`. */
export function chatBtw(req, emit) {
  const abort = new AbortController()
  asides.set(req.btw, abort)
  const send = (event) => emit({ kind: 'btw', btw: req.btw, ...event })
  aside(req, abort, send)
    .catch((e) => { if (!abort.signal.aborted) send({ error: String(e?.message ?? e) }) })
    .finally(() => { asides.delete(req.btw); send({ done: true }) })
  return {}
}

export function chatBtwCancel({ btw }) { asides.get(btw)?.abort(); return {} }

const answer = (run, id, value) => { runs.get(run)?.asks.get(id)?.(value); return {} }
export const chatAnswer = ({ run, id, allow, always }) => answer(run, id, { allow, always })
export const chatReply = ({ run, id, answers }) => answer(run, id, answers ?? null)
export const chatPlanReply = ({ run, id, decision, feedback }) => answer(run, id, { decision, feedback })

/** Los modelos de la cuenta: Claude los da su SDK; Codex los guarda en `models_cache.json`. */
export async function chatModels({ agent, executable, project }) {
  if (agent === 'copilot') return copilotModels({ executable, project })
  if (agent === 'opencode') return opencodeModels({ executable, project })
  const known = ['low', 'medium', 'high', 'xhigh', 'max']
  if (agent === 'codex') {
    const cache = JSON.parse(readText(join(codexHome(), 'models_cache.json')) || '{}')
    return (cache.models ?? []).filter((m) => m.visibility === 'list').sort((a, b) => (a.priority ?? 0) - (b.priority ?? 0)).map((m) => ({
      value: m.slug, name: m.display_name || m.slug, description: m.description ?? '',
      efforts: (m.supported_reasoning_levels ?? []).map((l) => l.effort).filter((e) => known.includes(e))
    }))
  }
  const { query } = await import('@anthropic-ai/claude-agent-sdk')
  // Una consulta que no envía nada, solo para preguntar y cerrar.
  const never = (async function* () { await new Promise(() => undefined) })()
  const q = query({ prompt: never, options: { cwd: project, settingSources: [], pathToClaudeCodeExecutable: executable } })
  try {
    return (await q.supportedModels()).map((m) => ({
      value: m.value, name: m.displayName, description: m.description,
      efforts: m.supportsEffort ? m.supportedEffortLevels : [], thinking: !!m.supportsAdaptiveThinking
    }))
  } finally { q.close() }
}

/** Los comandos «/»: los de Claude Code (con las skills del usuario y del proyecto) o los prompts de Codex. */
export async function chatCommands({ agent, executable, project }) {
  if (agent === 'copilot') return copilotCommands({ executable, project })
  if (agent === 'opencode') return opencodeCommands({ executable, project })
  if (agent === 'codex') return codexPrompts().map((p) => ({ name: `prompts:${p.name}`, description: p.description, hint: p.hint }))
  const { query } = await import('@anthropic-ai/claude-agent-sdk')
  const never = (async function* () { await new Promise(() => undefined) })()
  const q = query({ prompt: never, options: { cwd: project, settingSources: ['user', 'project', 'local'], pathToClaudeCodeExecutable: executable } })
  try {
    // El inicio y cierre de sesión son interactivos: van en una terminal.
    return (await q.supportedCommands()).filter((c) => !['login', 'logout'].includes(c.name)).map((c) => ({ name: c.name, description: c.description ?? '', hint: c.argumentHint ?? '' }))
  } finally { q.close() }
}

/**
 * «/mcp»: los servidores MCP y su estado. `action` es 'list', 'restart', 'connect' o 'disconnect' (con
 * `server` solo uno). OpenCode los mantiene vivos y admite todo; Claude solo los comprueba y reconecta;
 * Codex y Copilot los arrancan en cada mensaje y solo se listan (sin estado).
 */
export async function chatMcp({ agent, executable, project, action = 'list', server }) {
  const known = projectMcp(project)
  const scopeOf = (name, own) => known.find((s) => s.name === name)?.scope ?? own ?? ''
  // Lo que Claude llama «user», «local» y «project» es global, esta carpeta y .mcp.json.
  const fromClaude = { user: 'global', local: 'project', project: 'shared' }
  if (agent === 'opencode') {
    const list = await opencodeMcp({ executable, project, servers: known, action, server })
    return { servers: list.map((s) => ({ ...s, scope: scopeOf(s.name, 'global') })) }
  }
  if (agent === 'codex' || agent === 'copilot') {
    const names = new Set(known.map((s) => s.name))
    if (agent === 'codex') for (const name of configuredMcp(project)) names.add(name)
    return { servers: [...names].map((name) => ({ name, status: '', error: '', scope: scopeOf(name, 'global') })) }
  }
  const { query } = await import('@anthropic-ai/claude-agent-sdk')
  const never = (async function* () { await new Promise(() => undefined) })()
  const q = query({ prompt: never, options: { cwd: project, settingSources: ['user', 'project', 'local'], pathToClaudeCodeExecutable: executable } })
  const wait = async () => {
    let list = []
    for (let i = 0; i < 40; i++) {
      list = await q.mcpServerStatus()
      if (!list.some((s) => s.status === 'pending')) break
      await new Promise((resolve) => setTimeout(resolve, 250))
    }
    return list
  }
  try {
    if (action === 'restart') {
      for (const s of await wait()) if (!server || s.name === server) await q.reconnectMcpServer(s.name).catch(() => {})
    }
    return { servers: (await wait()).map((s) => ({ name: s.name, status: s.status, error: s.error ?? '', scope: scopeOf(s.name, fromClaude[s.scope]) })) }
  } finally { q.close() }
}

/** Una conversación guardada, como la muestra el chat en directo. */
export function historyOf(messages) {
  const out = []
  const tools = new Map()
  for (const m of messages) {
    if (m.type !== 'user' && m.type !== 'assistant') continue
    const parent = m.parent_tool_use_id || undefined
    const content = m.message?.content
    if (m.type === 'user') {
      for (const b of blocksOf(content)) {
        const tool = b.type === 'tool_result' ? tools.get(b.tool_use_id) : undefined
        if (tool) { tool.result = resultText(b.content); tool.error = !!b.is_error }
      }
      if (parent) continue
      const text = typeof content === 'string' ? content : blocksOf(content).map((b) => (b.type === 'text' ? String(b.text ?? '') : '')).join('').trim()
      if (text) out.push({ role: 'user', text })
      continue
    }
    if (typeof content === 'string') { if (content.trim()) out.push({ role: 'assistant', text: content, parent }); continue }
    for (const b of blocksOf(content)) {
      if (b.type === 'text' && b.text?.trim()) out.push({ role: 'assistant', text: b.text, parent })
      else if (b.type === 'thinking' && b.thinking?.trim()) out.push({ role: 'thinking', text: b.thinking, parent })
      else if (b.type === 'tool_use' && b.id && b.name) {
        const { name, input, body, file, sub } = toolOf(b)
        const tool = { role: 'tool', text: name, detail: input, body, file, sub, id: b.id, parent }
        tools.set(b.id, tool)
        out.push(tool)
      }
    }
  }
  return out
}

/** Una conversación guardada de Codex (las líneas de su archivo), como la muestra el chat. */
export function codexHistory(lines) {
  const out = []
  const tools = new Map()
  const textOf = (content) => (Array.isArray(content) ? content.map((c) => c?.text ?? '').join('\n') : String(content ?? '')).trim()
  for (const line of lines) {
    let d
    try { d = JSON.parse(line) } catch { continue }
    if (d.type !== 'response_item') continue
    const p = d.payload ?? {}
    if (p.type === 'message' && (p.role === 'user' || p.role === 'assistant')) {
      const text = textOf(p.content)
      // Lo que Codex mete por su cuenta (entorno, AGENTS.md) no lo escribió nadie.
      if (!text || (p.role === 'user' && /^(<|# AGENTS\.md)/.test(text))) continue
      out.push({ role: p.role, text: p.role === 'user' ? withoutPrompt(text) : text })
    } else if (p.type === 'reasoning') {
      const text = textOf(p.summary)
      if (text) out.push({ role: 'thinking', text })
    } else if (p.type === 'function_call' || p.type === 'custom_tool_call') {
      const input = String(p.arguments ?? p.input ?? '')
      const tool = { role: 'tool', text: p.name, detail: input.replace(/\s+/g, ' ').slice(0, 200), body: input.slice(0, 2000), id: p.call_id }
      tools.set(p.call_id, tool)
      out.push(tool)
    } else if (p.type === 'function_call_output' || p.type === 'custom_tool_call_output') {
      const tool = tools.get(p.call_id)
      if (tool) tool.result = textOf(p.output).slice(0, 4000)
    }
  }
  return out
}

export async function chatHistory({ session, project, agent, file }) {
  if (agent === 'opencode') return (await import('./opencode-history.mjs')).opencodeHistory(session, withoutPrompt)
  if (agent === 'codex') return codexHistory(readFileSync(file, 'utf8').split('\n'))
  const { getSessionMessages } = await import('@anthropic-ai/claude-agent-sdk')
  return historyOf(await getSessionMessages(session, { dir: project }))
}
