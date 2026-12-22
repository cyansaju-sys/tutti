// OpenCode en el chat: habla con su servicio local (`opencode serve --service`) con el cliente oficial.
// «/connect» conecta un proveedor desde el propio chat, sin pasar por ningún modelo.
import { readFileSync, realpathSync, statSync } from 'node:fs'
import { basename, join, relative, sep } from 'node:path'
import { pathToFileURL } from 'node:url'
import { decide } from './copilot.mjs'

const MEDIA = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp' }
const EFFORTS = ['low', 'medium', 'high', 'xhigh', 'max']
/** Los que van primero al conectar. */
const POPULAR = ['opencode', 'openai', 'anthropic', 'github-copilot', 'google', 'openrouter']
const NAMES = { read: 'Read', edit: 'Edit', write: 'Write', patch: 'Edit', shell: 'Bash', bash: 'Bash', glob: 'Search', grep: 'Search', webfetch: 'WebFetch', websearch: 'WebSearch', subagent: 'Agent', task: 'Agent' }

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

async function open(executable) {
  const { OpenCode } = await import('@opencode/client')
  const { Service } = await import('@opencode/client/service')
  const endpoint = await Service.ensure({ version: (v) => v.startsWith('2.'), command: [executable, 'serve', '--service'] })
  return OpenCode.make({ baseUrl: endpoint.url, headers: Service.headers(endpoint) })
}

/** La primera vez que se abre una carpeta el servicio la carga aparte y las listas llegan vacías. */
async function loaded(list) {
  for (let i = 0; i < 20; i++) {
    const { data } = await list()
    if (data.length) return data
    await sleep(250)
  }
  return []
}

const rule = (action, effect, resource = '*') => ({ action, resource, effect })
const ACTIONS = { Bash: 'shell', Read: 'read', Edit: 'edit', Write: 'edit', MultiEdit: 'edit', Glob: 'glob', Grep: 'grep', WebFetch: 'webfetch', WebSearch: 'websearch' }

/** Un permiso de `.tutti/settings.json` («Bash(npm test:*)», «Read(./secreto/**)», «mcp__x__y») como reglas. */
function translate(entry, effect) {
  const mcp = /^mcp__(.+?)(?:__(.+))?$/.exec(entry)
  if (mcp) return [rule(`${mcp[1]}_${mcp[2] ?? '*'}`, effect)]
  const [, tool, inner] = /^(\w+)(?:\((.*)\))?$/.exec(entry) ?? []
  const action = ACTIONS[tool]
  if (!action) return []
  if (!inner) return [rule(action, effect)]
  if (action === 'shell' && inner.endsWith(':*')) {
    const start = inner.slice(0, -2)
    return [rule(action, effect, start), rule(action, effect, `${start} *`)]
  }
  if (action === 'webfetch') return [rule(action, effect, `*${inner.replace(/^domain:/, '')}*`)]
  return [rule(action, effect, action === 'shell' ? inner : inner.replace(/^\.\//, ''))]
}

/** Los permisos del proyecto: lo denegado va al final porque manda la última regla que coincide. */
export const projectRules = (settings) => ['allow', 'ask', 'deny'].flatMap((effect) =>
  (Array.isArray(settings?.permissions?.[effect]) ? settings.permissions[effect] : [])
    .flatMap((entry) => (typeof entry === 'string' ? translate(entry, effect) : [])))

/** Lo que OpenCode puede hacer sin preguntar. Por defecto lo permite todo: aquí manda el modo del chat.
 * `readable` son las carpetas de fuera del proyecto con skills, steering y powers. */
export function rules(mode, settings, readable = [], mcp = []) {
  const out = [rule('*', 'ask'), ...['read', 'glob', 'grep', 'question', 'todowrite', 'webfetch', 'websearch'].map((a) => rule(a, 'allow')),
    rule('read', 'ask', '*.env'), rule('read', 'ask', '*.env.*'),
    ...readable.map((dir) => rule('external_directory', 'allow', `${dir}/*`)),
    // Los servidores del .mcp.json se usan sin preguntar.
    ...mcp.map((name) => rule(`${name}_*`, 'allow')),
    ...projectRules(settings)]
  if (mode === 'plan' || mode === 'explorer') out.push(rule('edit', 'deny'), rule('shell', 'deny'))
  return out
}

const matches = (pattern, value) => new RegExp(`^${pattern.split('*').map((p) => p.replace(/[.+?^${}()|[\]\\]/g, '\\$&')).join('.*')}$`).test(value)

/** Los «@archivo» del mensaje, adjuntos como en OpenCode. Solo los del proyecto que se leen sin preguntar. */
export function mentioned(project, text, permissions) {
  const files = new Map()
  for (const [, name] of text.matchAll(/(?:^|\s)@(\S+)/g)) {
    try {
      const path = realpathSync(join(project, name))
      const inside = relative(realpathSync(project), path)
      const info = statSync(path)
      if (inside.startsWith('..') || !info.isFile() || info.size > 256 * 1024) continue
      const resource = inside.split(sep).join('/')
      const effect = permissions.findLast((r) => matches(r.action, 'read') && matches(r.resource, resource))?.effect
      if (effect === 'allow') files.set(path, { uri: pathToFileURL(path).href, name: basename(path) })
    } catch { /* no es un archivo: queda como texto */ }
  }
  return [...files.values()]
}

// ${VAR} y ${VAR:-por defecto}, como en el .mcp.json de Claude Code
export const env = (s) => s.replace(/\$\{([A-Za-z_]\w*)(?::-([^}]*))?\}/g, (_, k, d) => process.env[k] ?? d ?? '')
export const values = (o) => Object.fromEntries(Object.entries(o ?? {}).map(([k, v]) => [k, env(v)]))

/** Un servidor de `.mcp.json` (como lo da `projectMcp`) en el formato de OpenCode. */
export const mcpConfig = ({ config }) => (config.url
  ? { type: 'remote', url: env(config.url), ...(config.http_headers ? { headers: values(config.http_headers) } : {}) }
  : { type: 'local', command: [config.command, ...(config.args ?? [])].map(env), ...(config.env ? { environment: values(config.env) } : {}) })

/** Lo que Tutti ha añadido al servicio en cada carpeta, para rehacerlo si cambia el `.mcp.json`. */
const added = new Map()

/** Da a OpenCode los servidores MCP del proyecto. Los que ya tiene en su configuración no se tocan. */
async function syncMcp(client, project, servers) {
  const location = { directory: project }
  const mine = added.get(project) ?? new Map()
  added.set(project, mine)
  const present = new Set((await client.mcp.list({ location })).data.map((s) => s.name))
  for (const name of mine.keys()) {
    if (servers.some((s) => s.name === name)) continue
    await client.experimental.mcp.remove({ server: name, location })
    mine.delete(name)
  }
  for (const server of servers) {
    const config = mcpConfig(server)
    const key = JSON.stringify(config)
    if (present.has(server.name) && (!mine.has(server.name) || mine.get(server.name) === key)) continue
    await client.experimental.mcp.add({ server: server.name, location, config })
    mine.set(server.name, key)
  }
  // Mientras conecta, sus herramientas no entran en el mensaje.
  for (let i = 0; i < 40; i++) {
    const { data } = await client.mcp.list({ location })
    if (!data.some((s) => mine.has(s.name) && s.status.status === 'pending')) return
    await sleep(250)
  }
}

/**
 * Los servidores MCP del servicio de OpenCode para esta carpeta. `action` es 'list', 'restart',
 * 'connect' o 'disconnect'; con `server` solo toca ese y sin él, todos.
 */
export async function opencodeMcp({ executable, project, servers, action, server }) {
  const client = await open(executable)
  const location = { directory: project }
  await syncMcp(client, project, servers)
  const { data } = await client.mcp.list({ location })
  const names = data.map((s) => s.name).filter((name) => !server || name === server)
  const call = (verb, name) => client.experimental.mcp[verb]({ server: name, location }).catch(() => {})
  for (const name of names) {
    if (action === 'restart' || action === 'disconnect') await call('disconnect', name)
    if (action === 'restart' || action === 'connect') await call('connect', name)
  }
  let now = data
  for (let i = 0; i < 40; i++) {
    now = (await client.mcp.list({ location })).data
    if (!now.some((s) => s.status.status === 'pending')) break
    await sleep(250)
  }
  return now.map((s) => ({ name: s.name, status: s.status.status, error: s.status.error ?? '' }))
}

/** Qué hacer cuando pide permiso: 'allow', 'reject' o 'ask'. Una lectura que pregunta es de un `.env`. */
export const judge = (mode, action) => decide(mode, action === 'edit' ? 'edit' : 'other')

const textOf = (content) => (content ?? []).map((c) => c.text ?? c.name ?? '').join('\n').slice(0, 4000)

export function toolOf(id, name, input = {}) {
  const file = input.filePath ?? input.file_path ?? input.path
  const summary = input.command ?? file ?? input.pattern ?? input.url ?? input.query ?? input.description ?? ''
  const body = typeof input.command === 'string' ? `$ ${input.command}` : JSON.stringify(input, null, 2).slice(0, 2000)
  return { kind: 'tool', id, name: NAMES[name] ?? name, input: String(summary).slice(0, 200), body, file: typeof file === 'string' ? file : undefined }
}

/** Cada evento del servicio como eventos del chat. `state` recuerda el nombre de cada herramienta. */
export function chatEvents({ type, data }, state) {
  switch (type) {
    case 'session.text.started': return [{ kind: 'blockstart', think: false }]
    case 'session.text.delta': return [{ kind: 'delta', text: data.delta, think: false }]
    case 'session.reasoning.started': return [{ kind: 'blockstart', think: true }]
    case 'session.reasoning.delta': return [{ kind: 'delta', text: data.delta, think: true }]
    case 'session.tool.input.started': state.tools.set(data.id, data.name); return []
    case 'session.tool.called': return [toolOf(data.id, state.tools.get(data.id) ?? 'Tool', data.input)]
    case 'session.tool.success': return [{ kind: 'toolResult', id: data.id, text: textOf(data.content), error: false }]
    case 'session.tool.failed': return [{ kind: 'toolResult', id: data.id, text: data.error?.message ?? textOf(data.content), error: true }]
    case 'session.step.ended': {
      const t = data.tokens ?? {}
      return [{ kind: 'usage', cost: data.cost ?? 0, input: t.input ?? 0, output: (t.output ?? 0) + (t.reasoning ?? 0), cacheRead: t.cache?.read ?? 0, cacheWrite: t.cache?.write ?? 0 }]
    }
    default: return []
  }
}

/** Un campo de formulario de OpenCode como pregunta del chat. */
export function questionOf(field, title) {
  const options = field.type === 'boolean'
    ? [{ label: 'true', description: '' }, { label: 'false', description: '' }]
    : (field.options ?? []).map((o) => ({ label: o.label ?? String(o.value), description: o.description ?? '' }))
  return { question: field.title ?? field.description ?? field.key, header: title, multiSelect: field.type === 'multiselect', options }
}

/** Lo contestado en el valor que espera el campo. */
export function valueOf(field, text) {
  const value = (label) => field.options?.find((o) => (o.label ?? String(o.value)) === label)?.value ?? label
  if (field.type === 'multiselect') return text.split(', ').map(value)
  if (field.type === 'boolean') return text === 'true'
  if (field.type === 'number' || field.type === 'integer') return Number(text)
  return value(text)
}

const applies = (field, answer) => (field.when ?? []).every((w) => (w.op === 'neq' ? answer[w.key] !== w.value : answer[w.key] === w.value))

/** Pregunta los campos uno a uno (unos dependen de otros). `null` si el usuario los omite. */
async function fill(fields, title, run, ask) {
  const answer = {}
  for (const field of fields ?? []) {
    if (field.type === 'external' || !applies(field, answer)) continue
    if (field.hidden) { if (field.default !== undefined) answer[field.key] = field.default; continue }
    const question = questionOf(field, title)
    const text = await question1(question, run, ask)
    if (text === null) return null
    answer[field.key] = valueOf(field, text)
  }
  return answer
}

/** Una sola pregunta; devuelve lo contestado o `null`. */
const question1 = (question, run, ask) =>
  ask(run.abort.signal, { kind: 'question', questions: [question] }, null, (answers) => answers?.[question.question] ?? null)

export function findProvider(list, wanted) {
  const q = wanted.trim().toLowerCase()
  const exact = list.find((i) => i.id.toLowerCase() === q || i.name.toLowerCase() === q)
  if (exact) return exact
  const close = list.filter((i) => i.id.toLowerCase().includes(q) || i.name.toLowerCase().includes(q))
  return close.length === 1 ? close[0] : null
}

/** Primero los populares y después el resto por nombre, con dónde empieza cada grupo. */
export function providers(list, texts) {
  const popular = POPULAR.map((id) => list.find((i) => i.id === id)).filter(Boolean)
  const rest = list.filter((i) => !POPULAR.includes(i.id)).sort((a, b) => a.name.localeCompare(b.name))
  return { shown: [...popular, ...rest], sections: [{ at: 0, title: texts.popular }, { at: popular.length, title: texts.services }] }
}

const fillText = (text, values) => Object.entries(values).reduce((out, [k, v]) => out.replaceAll(`{${k}}`, v), text)

/** «/connect [proveedor]»: elige proveedor y forma de entrar, y guarda la conexión en OpenCode. */
async function connect(client, req, wanted, run, send, ask) {
  const texts = req.texts
  const location = { directory: req.project }
  const say = (text) => { send({ kind: 'blockstart', think: false }); send({ kind: 'delta', text, think: false }) }
  const list = await loaded(() => client.integration.list({ location }))

  if (!wanted) {
    const { shown, sections } = providers(list, texts)
    wanted = await question1({
      question: texts.provider, header: 'Tutti Code', multiSelect: false, picker: true, sections,
      options: shown.map((i) => ({ label: i.name, description: i.connections.length ? texts.already : '' }))
    }, run, ask)
    if (wanted === null) return
  }
  const provider = findProvider(list, wanted)
  if (!provider) return say(fillText(texts.unknown, { name: wanted }))

  const methods = provider.methods.filter((m) => m.type === 'key' || m.type === 'oauth')
  if (!methods.length) return say(fillText(texts.noMethod, { name: provider.name }))
  const label = (m) => m.label ?? texts.apiKey
  let method = methods[0]
  if (methods.length > 1) {
    const chosen = await question1({ question: texts.method, header: provider.name, multiSelect: false, picker: true, options: methods.map((m) => ({ label: label(m), description: '' })) }, run, ask)
    method = methods.find((m) => label(m) === chosen)
    if (!method) return
  }

  const answer = await fill(method.form, provider.name, run, ask)
  if (answer === null) return
  const target = { integrationID: provider.id, location }
  const extra = Object.keys(answer).length ? { answer } : {}

  if (method.type === 'key') {
    const key = await question1({ question: texts.key, header: provider.name, multiSelect: false, picker: true, options: [], secret: true }, run, ask)
    if (!key) return
    await client.integration.connect.key({ ...target, ...extra, key: key.trim() })
  } else {
    const { data: attempt } = await client.integration.oauth.connect({ ...target, ...extra, methodID: method.id })
    const cancel = () => client.integration.oauth.cancel({ ...target, attemptID: attempt.attemptID }).catch(() => {})
    say(`${attempt.instructions}\n\n[${attempt.url}](${attempt.url})`)
    if (attempt.mode === 'code') {
      const code = await question1({ question: texts.code, header: provider.name, multiSelect: false, options: [], secret: true }, run, ask)
      if (!code) return cancel()
      await client.integration.oauth.complete({ ...target, attemptID: attempt.attemptID, code: code.trim() })
    }
    for (;;) {
      if (run.abort.signal.aborted) return cancel()
      const { data: state } = await client.integration.oauth.status({ ...target, attemptID: attempt.attemptID })
      if (state.status === 'complete') break
      if (state.status !== 'pending') return say(fillText(texts.failed, { name: provider.name, error: state.message ?? state.status }))
      await sleep(1500)
    }
  }
  say(fillText(texts.connected, { name: provider.name }))
  send({ kind: 'reload' }) // hay modelos nuevos
}

/** `proveedor/modelo`; el modelo puede llevar barras. */
export function modelRef(value, variant) {
  const at = value.indexOf('/')
  if (at < 0) return null
  return { providerID: value.slice(0, at), id: value.slice(at + 1), ...(variant ? { variant } : {}) }
}

const command = (text) => /^\/([\w:.-]+)(?:\s+([\s\S]*))?$/.exec(text.trim())

/** Los comandos de la interfaz de OpenCode que su API no lista: «/compact», «/undo» y «/redo». */
async function builtin(client, name, req, send) {
  const say = (text) => { send({ kind: 'blockstart', think: false }); send({ kind: 'delta', text, think: false }) }
  const sessionID = req.session
  if (!sessionID) return say(req.texts.noSession)
  if (name === 'redo') {
    await client.session.revert.clear({ sessionID })
    return say(req.texts.redone)
  }
  if (name === 'compact') {
    await client.session.compact({ sessionID })
    await client.experimental.session.wait({ sessionID })
    return say(req.texts.compacted)
  }
  // Cada «/undo» retrocede un mensaje más desde donde quedó el anterior.
  const staged = (await client.session.get({ sessionID })).revert?.messageID
  const { data } = await client.message.list({ sessionID, type: 'user', order: 'desc', limit: 100 })
  const last = data[staged ? data.findIndex((m) => m.id === staged) + 1 : 0]
  if (!last) return say(req.texts.noSession)
  await client.session.revert.stage({ sessionID, messageID: last.id, files: true })
  say(fillText(req.texts.undone, { text: last.text.split('\n---\n').pop().trim().slice(0, 80) }))
}

/** Una vuelta del chat. `ask` deja una petición abierta hasta que el usuario conteste. */
export async function sendOpencode(req, run, send, ask, prompt) {
  const client = await open(req.executable)
  const slash = command(req.text)
  if (slash?.[1] === 'connect') return connect(client, req, (slash[2] ?? '').trim(), run, send, ask)
  if (['compact', 'undo', 'redo'].includes(slash?.[1])) return builtin(client, slash[1], req, send)

  const location = { directory: req.project }
  if (req.settings?.error) send({ kind: 'error', message: req.settings.error })
  // Un servidor que falle no impide hablar con el agente.
  await syncMcp(client, req.project, req.mcp ?? []).catch((e) => send({ kind: 'error', message: `MCP: ${e.message}` }))
  const permissions = rules(req.mode, req.settings?.settings, req.readable, (req.mcp ?? []).map((s) => s.name))
  let sessionID = req.session
  if (!sessionID) sessionID = (await client.session.create({ location, permissions })).id
  else await client.session.update({ sessionID, permissions })
  send({ kind: 'session', id: sessionID })
  await client.session.switchAgent({ sessionID, agent: req.mode === 'plan' || req.mode === 'explorer' ? 'plan' : 'build' })
  const model = req.model && modelRef(req.model, req.effort)
  if (model) await client.session.switchModel({ sessionID, model })

  const stream = new AbortController()
  const stop = () => { client.session.interrupt({ sessionID }).catch(() => {}); stream.abort() }
  run.abort.signal.addEventListener('abort', stop, { once: true })
  const events = client.event.subscribe(undefined, { signal: stream.signal })[Symbol.asyncIterator]()
  try {
    await events.next() // «server.connected»: ya se escucha y no se pierde nada

    const files = (req.images ?? []).map((path) => ({ uri: `data:${MEDIA[path.split('.').pop().toLowerCase()] ?? 'image/png'};base64,${readFileSync(path).toString('base64')}`, name: path.split('/').pop() }))
    files.push(...mentioned(req.project, req.text, permissions))
    // «/init» es el de Tutti, como con los demás agentes.
    const known = slash && slash[1] !== 'init' ? (await client.command.list({ location })).data.some((c) => c.name === slash[1]) : false
    // Sin esperarla: mientras tanto hay que atender sus eventos y permisos.
    let refused
    const call = known
      ? client.session.command({ sessionID, name: slash[1], text: slash[2] ?? '', files })
      : client.session.prompt({ sessionID, text: prompt, files })
    call.catch((e) => { refused = e; stream.abort() })

    const state = { tools: new Map() }
    const sessions = new Set([sessionID]) // y las de sus subagentes
    for (;;) {
      let next
      try { next = await events.next() } catch (e) { if (refused) throw refused; throw e }
      if (next.done) break
      const event = next.value
      const data = event.data ?? {}
      if (event.type === 'session.created' && sessions.has(data.info?.parentID ?? data.parentID)) sessions.add(data.sessionID ?? data.info?.id)
      if (event.type === 'permission.asked' && sessions.has(data.sessionID)) { permit(client, req.mode, data, run, ask); continue }
      if (event.type === 'form.created' && sessions.has(data.form.sessionID)) { answerForm(client, data.form, run, ask); continue }
      if (data.sessionID !== sessionID) continue
      for (const e of chatEvents(event, state)) send(e)
      if (event.type === 'session.execution.failed') send({ kind: 'error', message: data.error?.message ?? 'Tutti Code' })
      if (event.type.startsWith('session.execution.') && event.type !== 'session.execution.started') break
    }
    if (refused) throw refused
  } finally {
    stream.abort()
  }
}

async function permit(client, mode, request, run, ask) {
  const name = NAMES[request.action] ?? request.action
  const reply = (allow) => client.permission.reply({ sessionID: request.sessionID, requestID: request.id, decision: allow ? 'once' : 'reject' }).catch(() => {})
  let choice = judge(mode, request.action)
  if (choice === 'ask' && run.allowed.has(name)) choice = 'allow'
  if (choice !== 'ask') return reply(choice === 'allow')
  const input = request.resources.join(' ').slice(0, 200)
  // «Siempre» lo recuerda Tutti en el proyecto: a OpenCode solo se le permite esta vez.
  return ask(run.abort.signal, { kind: 'permission', tool: name, input }, { allow: false }, ({ allow, always }) => {
    if (allow && always) run.allowed.add(name)
    return reply(allow)
  })
}

async function answerForm(client, form, run, ask) {
  const target = { sessionID: form.sessionID, formID: form.id }
  const answer = await fill(form.fields, form.title, run, ask)
  const done = answer === null ? client.session.form.cancel(target) : client.session.form.reply({ ...target, answer })
  await done.catch(() => {})
}

export async function opencodeModels({ executable, project }) {
  const client = await open(executable)
  const location = { directory: project }
  const models = await loaded(() => client.model.list({ location }))
  const first = (await client.model.default({ location })).data
  const value = (m) => `${m.providerID}/${m.id}`
  // El de partida va el primero y los de cada proveedor, juntos.
  const rank = (m) => (first && m.providerID === first.providerID ? (m.id === first.id ? 0 : 1) : 2)
  return models.filter((m) => m.enabled)
    .sort((a, b) => rank(a) - rank(b) || a.providerID.localeCompare(b.providerID))
    .map((m) => ({ value: value(m), name: m.name, description: m.providerID, efforts: m.variants.map((v) => v.id).filter((v) => EFFORTS.includes(v)) }))
}

export async function opencodeCommands({ executable, project }) {
  const client = await open(executable)
  const commands = await loaded(() => client.command.list({ location: { directory: project } }))
  return commands.map((c) => ({ name: c.name, description: c.description ?? '', hint: '' }))
}
