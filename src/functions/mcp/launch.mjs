// Generado por Tutti. Arranca el servidor <nombre> de .mcp.json desde la raiz del proyecto: edita .mcp.json, no este archivo.
import { spawn } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..')
const name = process.argv[2]
const fail = (message) => { console.error(message); process.exit(1) }
let server
try { server = JSON.parse(readFileSync(join(root, '.mcp.json'), 'utf8')).mcpServers?.[name] } catch (e) { fail(`No se pudo leer .mcp.json: ${e.message}`) }
if (!server) fail(`No esta en .mcp.json: ${name}`)
// ${VAR} y ${VAR:-por defecto}, como en .mcp.json de Claude Code
const expand = (s) => String(s).replace(/\$\{([A-Za-z_][A-Za-z0-9_]*)(?::-([^}]*))?\}/g, (_, k, d) => process.env[k] ?? d ?? '')
const command = Array.isArray(server.command) ? [...server.command, ...(server.args ?? [])] : [server.command, ...(server.args ?? [])]
if (!command[0]) fail(`${name} no es un servidor local`)
const env = { ...process.env }
for (const [k, v] of Object.entries({ ...server.environment, ...server.env })) env[k] = expand(v)
const child = spawn(expand(command[0]), command.slice(1).map(expand), { cwd: root, env, stdio: 'inherit', shell: process.platform === 'win32' })
child.on('error', (e) => fail(e.message))
child.on('exit', (code, signal) => process.exit(code ?? (signal ? 1 : 0)))
for (const s of ['SIGINT', 'SIGTERM']) process.on(s, () => child.kill(s))
