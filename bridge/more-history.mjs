// Las sesiones de Antigravity, Copilot y Kiro. Solo lee. `keep` dice si una carpeta es del proyecto
// y `short` recorta los nombres, como con las demás.
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

/** Milisegundos a partir de segundos, milisegundos o una fecha escrita (sin zona, es UTC). */
export function toMs(value) {
  const n = Number(value)
  if (Number.isFinite(n) && n > 0) return n < 1e11 ? n * 1000 : n
  const text = String(value ?? '')
  return Date.parse(/^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d(\.\d+)?$/.test(text) ? `${text.replace(' ', 'T')}Z` : text) || 0
}

/** Las carpetas de una conversación de Antigravity: una lista JSON de rutas o de `file://`. */
export function workspaces(raw) {
  let list
  try { list = [JSON.parse(raw)].flat() } catch { list = String(raw ?? '').split(',') }
  return list.filter((u) => typeof u === 'string' && u).map((u) => {
    try { return u.startsWith('file://') ? fileURLToPath(u) : u } catch { return u }
  })
}

async function rows(file, sql) {
  if (!existsSync(file)) return []
  let db
  try {
    const { DatabaseSync } = await import('node:sqlite')
    db = new DatabaseSync(file, { readOnly: true })
    return db.prepare(sql).all()
  } catch { return [] } finally { db?.close() }
}

export async function agySessions(keep, short, file = join(homedir(), '.gemini', 'antigravity-cli', 'conversation_summaries.db')) {
  const found = await rows(file, 'select conversation_id, title, preview, last_modified_time, workspace_uris from conversation_summaries where killed = 0')
  return found.flatMap((r) => {
    const cwd = workspaces(r.workspace_uris).find(keep)
    return cwd ? [{ command: 'agy', id: r.conversation_id, title: short(String(r.title || r.preview || '')), cwd, tokens: 0, end: toMs(r.last_modified_time), file }] : []
  })
}

export async function copilotSessions(keep, short, file = join(process.env.COPILOT_HOME || join(homedir(), '.copilot'), 'session-store.db')) {
  // Sin ningún turno no hay nada que retomar.
  const found = await rows(file, `select s.id, s.cwd, s.summary, s.updated_at,
    (select user_message from turns t where t.session_id = s.id order by turn_index limit 1) as first
    from sessions s where exists (select 1 from turns t where t.session_id = s.id)`)
  return found.filter((r) => r.cwd && keep(r.cwd))
    .map((r) => ({ command: 'copilot', id: r.id, title: short(String(r.summary || r.first || '')), cwd: r.cwd, tokens: 0, end: toMs(r.updated_at), file }))
}

/** `~/.kiro/sessions/<espacio>/sess_<id>/session.json`. */
export function kiroSessions(keep, short, root = join(process.env.KIRO_HOME || join(homedir(), '.kiro'), 'sessions')) {
  const list = (dir) => { try { return readdirSync(dir) } catch { return [] } }
  return list(root).flatMap((space) => list(join(root, space)).filter((name) => name.startsWith('sess_')).flatMap((name) => {
    const folder = join(root, space, name)
    try {
      const data = JSON.parse(readFileSync(join(folder, 'session.json'), 'utf8'))
      const cwd = (data.workspacePaths ?? []).find(keep)
      return cwd ? [{ command: 'kiro-cli', id: data.id ?? name, title: short(String(data.title ?? '')), cwd, tokens: 0, end: toMs(data.lastModifiedAt ?? data.createdAt), file: folder }] : []
    } catch { return [] }
  }))
}
