// Las sesiones de los agentes hechas en un proyecto (o en sus subcarpetas). Solo lee.
import { readFileSync, readdirSync, realpathSync } from 'node:fs'
import { homedir } from 'node:os'
import { basename, isAbsolute, join, relative, resolve } from 'node:path'
import { codexTitles } from './codex.mjs'
import { agySessions, copilotSessions, kiroSessions } from './more-history.mjs'
import { opencodeSessions } from './opencode-history.mjs'
import { eachLine, recent } from './usage.mjs'

const LIMIT = 100

const real = (path) => { try { return realpathSync.native(path) } catch { return path } }

export function inProject(cwd, project) {
  if (!cwd) return false
  const rel = relative(real(project), real(cwd))
  return rel === '' || (!rel.startsWith('..') && !isAbsolute(rel))
}

const short = (text) => text.replace(/\s+/g, ' ').trim().slice(0, 90)

/** Sin lo que Tutti pone delante del primer mensaje a Codex y Copilot. */
export const withoutPrompt = (text) => (/^(Formatos de lo que se guarda|El terminal ya está en la carpeta|Guías del proyecto \(steering\)|Otras guías)/.test(text) && text.includes('\n\n---\n\n') ? text.slice(text.indexOf('\n\n---\n\n') + 7) : text)

/** El texto que escribió el usuario, no lo que mete la herramienta (empieza por «<»). */
function typed(content) {
  const parts = typeof content === 'string' ? [{ text: content }] : Array.isArray(content) ? content : []
  const found = parts.map((p) => p?.text?.trim?.() ?? '').find((text) => text && !text.startsWith('<'))
  return found ? short(withoutPrompt(found)) : ''
}

async function claudeSession(file) {
  let cwd = '', title = '', prompt = '', end = 0
  const messages = new Map()
  await eachLine(file, '', (d) => {
    cwd ||= d.cwd ?? ''
    if (d.type === 'ai-title') title = d.aiTitle || title
    else if (d.type === 'user' && !d.isMeta) prompt ||= typed(d.message?.content)
    else if (d.type === 'assistant' && d.message?.usage && d.timestamp) {
      const u = d.message.usage
      messages.set(`${d.message.id}|${d.requestId}`, (u.input_tokens ?? 0) + (u.output_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0))
      end = Math.max(end, Date.parse(d.timestamp))
    }
  })
  const tokens = [...messages.values()].reduce((a, b) => a + b, 0)
  return { command: 'claude', id: basename(file, '.jsonl'), title: title || prompt, cwd, tokens, end, file }
}

/** Los títulos que da el SDK (el puesto por el usuario, el resumen o el primer mensaje). */
async function claudeTitles(project) {
  try {
    const { listSessions } = await import('@anthropic-ai/claude-agent-sdk')
    const sessions = await listSessions({ dir: project })
    return new Map(sessions.map((s) => [s.sessionId, short(s.customTitle || s.summary || s.firstPrompt || '')]))
  } catch { return new Map() }
}

async function claude(project) {
  const root = join(homedir(), '.claude', 'projects')
  // Claude nombra cada carpeta con la ruta, cambiando por «-» lo que no es letra ni número.
  const encoded = project.replace(/[^A-Za-z0-9]/g, '-')
  let folders = []
  try { folders = readdirSync(root).filter((f) => f === encoded || f.startsWith(`${encoded}-`)) } catch { return [] }
  const files = folders.flatMap((f) => recent(join(root, f), 0, 0))
  const titles = await claudeTitles(project)
  const found = []
  for (const file of files) {
    const session = await claudeSession(file)
    if (!session.end || !inProject(session.cwd, project)) continue
    session.title = titles.get(session.id) || session.title
    found.push(session)
  }
  return found
}

async function codexSession(file) {
  let meta = null, prompt = '', end = 0, tokens = 0
  await eachLine(file, '', (d) => {
    const p = d.payload ?? {}
    if (d.type === 'session_meta') meta ??= p
    end = Math.max(end, Date.parse(d.timestamp ?? '') || 0)
    if (d.type === 'response_item' && p.type === 'message' && p.role === 'user') prompt ||= typed(p.content)
    const u = p.type === 'token_count' && p.info?.total_token_usage
    if (u) tokens = Math.max(tokens, Math.max(0, (u.input_tokens ?? 0) - (u.cached_input_tokens ?? 0)) + (u.output_tokens ?? 0))
  })
  if (!meta?.id) return null
  return { command: 'codex', id: meta.id, title: prompt, cwd: meta.cwd, tokens, end, file }
}

/** La primera línea dice de qué carpeta es: así no se leen enteras las de otros proyectos. */
function codexCwd(file) {
  try {
    const text = readFileSync(file, 'utf8')
    return JSON.parse(text.slice(0, text.indexOf('\n'))).payload?.cwd ?? ''
  } catch { return '' }
}

async function codex(project, executable) {
  const root = process.env.CODEX_HOME || join(homedir(), '.codex')
  const names = new Map()
  await eachLine(join(root, 'session_index.jsonl'), '"thread_name"', (d) => names.set(d.id, short(String(d.thread_name))))
  let titles = null
  const found = []
  for (const file of recent(join(root, 'sessions'), 0, 3)) {
    // De otro proyecto: no se lee entera.
    if (!inProject(codexCwd(file), project)) continue
    const session = await codexSession(file)
    if (!session) continue
    // El servidor solo se arranca si hay alguna sesión que nombrar.
    titles ??= await codexTitles(executable).catch(() => new Map())
    session.title = short(titles.get(session.id) || '') || names.get(session.id) || session.title
    found.push(session)
  }
  return found
}

export async function history({ project: given, codex: executable } = {}) {
  if (!given) return []
  // Sin la barra final: de la ruta sale el nombre de la carpeta de Claude.
  const project = resolve(given)
  const keep = (cwd) => inProject(cwd, project)
  const named = (text) => short(withoutPrompt(text))
  const found = (await Promise.all([claude(project), codex(project, executable), opencodeSessions(keep, short),
    agySessions(keep, short), copilotSessions(keep, named), kiroSessions(keep, short)])).flat()
  return found.sort((a, b) => b.end - a.end).slice(0, LIMIT)
}
