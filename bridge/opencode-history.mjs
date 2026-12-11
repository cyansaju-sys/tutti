// Las sesiones de OpenCode: las de su terminal y las del chat de Tutti viven en la misma base de
// datos. Solo lee.
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { toolOf } from './opencode.mjs'

export const dbPath = () => join(process.env.XDG_DATA_HOME || join(homedir(), '.local', 'share'), 'opencode', 'opencode.db')

async function open() {
  const file = dbPath()
  if (!existsSync(file)) return null
  try {
    const { DatabaseSync } = await import('node:sqlite')
    return new DatabaseSync(file, { readOnly: true })
  } catch { return null }
}

/** Las del proyecto (sin las de sus subagentes ni las archivadas). `keep` dice si la carpeta cuenta. */
export async function opencodeSessions(keep, short) {
  const db = await open()
  if (!db) return []
  try {
    const exists = db.prepare("select 1 from sqlite_master where type = 'table' and name = ?")
    const table = ['session_v2', 'session'].find((name) => exists.get(name))
    if (!table) return []
    const columns = new Set(db.prepare(`pragma table_info(${table})`).all().map((c) => c.name))
    const tokens = ['tokens_input', 'tokens_output', 'tokens_reasoning'].filter((c) => columns.has(c)).join(' + ') || '0'
    const archived = columns.has('time_archived') ? 'and time_archived is null' : ''
    const rows = db.prepare(`select id, directory, title, time_updated, ${tokens} as tokens from ${table} where parent_id is null ${archived} order by time_updated desc limit 500`).all()
    return rows
      .filter((r) => keep(r.directory))
      .map((r) => ({ command: 'opencode', id: r.id, title: short(String(r.title ?? '')), cwd: r.directory, tokens: Number(r.tokens) || 0, end: Number(r.time_updated) || 0, file: dbPath() }))
  } catch { return [] } finally { db.close() }
}

const resultOf = (content) => (content ?? []).map((c) => c.text ?? c.name ?? '').join('\n').slice(0, 4000)

/** Una conversación guardada de OpenCode, como la muestra el chat en directo. */
export async function opencodeHistory(session, withoutPrompt = (text) => text) {
  const db = await open()
  if (!db) return []
  try {
    const messages = db.prepare("select id, type, data from session_message where session_id = ? and type in ('user', 'assistant') order by seq").all(session)
    const parts = new Map()
    for (const p of db.prepare('select message_id, data from session_part where session_id = ? order by message_id, ordinal').all(session)) {
      let data
      try { data = JSON.parse(p.data) } catch { continue }
      if (!parts.has(p.message_id)) parts.set(p.message_id, [])
      parts.get(p.message_id).push(data)
    }
    const out = []
    for (const m of messages) {
      let data
      try { data = JSON.parse(m.data) } catch { continue }
      if (m.type === 'user') {
        const text = String(data.text ?? '').trim()
        if (text) out.push({ role: 'user', text: withoutPrompt(text) })
        continue
      }
      for (const part of parts.get(m.id) ?? []) {
        if (part.type === 'text' && part.text?.trim()) out.push({ role: 'assistant', text: part.text })
        else if (part.type === 'reasoning' && part.text?.trim()) out.push({ role: 'thinking', text: part.text })
        else if (part.type === 'tool' && part.id && part.name) {
          const { name, input, body, file } = toolOf(part.id, part.name, part.state?.input)
          const tool = { role: 'tool', text: name, detail: input, body, file, id: part.id }
          if (part.state?.status === 'completed') tool.result = resultOf(part.state.content)
          else if (part.state?.status === 'error') { tool.result = String(part.state.error?.message ?? ''); tool.error = true }
          out.push(tool)
        }
      }
    }
    return out
  } catch { return [] } finally { db.close() }
}
