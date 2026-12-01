import { clsx } from 'clsx'
import { Fragment, useEffect, useState } from 'react'
import { Menu } from '@/components/Menu'
import { MdOutlineSmartToy, MdOutlineFolderOpen, MdAdd, MdDeleteOutline, MdFilterList, MdFlag, MdMailOutline, MdFullscreen, MdFullscreenExit, MdKeyboardArrowDown, MdMoreHoriz, MdClose, MdCreateNewFolder, MdPlayArrow, MdSearch, MdTerminal } from 'react-icons/md'
import { FileIcon } from '@/components/FileIcon'
import { AgentIcon } from './AgentIcon'
import { useStore, type Pane } from '@/store'
import { Kbd } from '@/components/ui'
import { useT } from '@/lib/i18n'
import { TerminalPane } from './TerminalPane'
import { ProblemsPanel } from './ProblemsPanel'
import { useProblems } from '../lib/problems'
import { EditorArea, DocTab } from '@/features/files/components/EditorArea'
import { TAB, TAB_ON, TAB_OFF, TAB_ROW, TAB_TRACK } from '@/components/tabs'
import { elapsed, resumeArgs, short } from '@/lib/format'
import { ROLES_DIR } from '@/shared/rolesDir'
import type { SessionInfo } from '@/shared/types'
import { PlayRolesDialog } from '@/features/files/views/FilesView'

/** Pestaña de un agente en la barra superior: solo se ve el cuerpo del activo (los demás siguen vivos, ocultos). */
const SHOWN_PROJECTS = 5
const LINK = 'flex items-center gap-2.5 rounded-lg border border-line px-3 py-2 text-left text-[12.5px] text-text transition-colors hover:border-accent hover:bg-accent-bg'

export function PaneTab({ pane, active }: { pane: Pane; active: boolean }) {
  const t = useT()
  const closePane = useStore((s) => s.closePane)
  const leader = useStore((s) => pane.kind === 'agent' && s.paneLeader === pane.id)
  const canLead = useStore((s) => pane.kind === 'agent' && !!s.paneLeader && s.paneLeader !== pane.id)
  const parent = useStore((s) => (pane.parentId ? s.panes.find((p) => p.id === pane.parentId) : undefined))
  const asking = useStore((s) => s.paneAsking.includes(pane.id))
  const pending = useStore((s) => s.paneInbox[pane.id] ?? 0)
  const role = useStore((s) => s.paneRoles[pane.id])
  const busy = useStore((s) => s.paneBusy.includes(pane.id))          // sacando texto ahora mismo: trabajando
  // cuánto lleva abierto: se redibuja cada medio minuto
  const [now, setNow] = useState(Date.now())
  useEffect(() => { const timer = setInterval(() => setNow(Date.now()), 30_000); return () => clearInterval(timer) }, [])
  return (
    <>
      {/* preventDefault: si no, al pulsar la pestaña el navegador quita el foco a la terminal justo después de dárselo */}
      <div onMouseDown={(e) => { e.preventDefault(); useStore.getState().focusPane(pane.id) }} className={clsx(TAB, 'min-w-[110px] max-w-[220px] cursor-pointer pl-2.5 pr-1', active ? TAB_ON : role?.working ? 'bg-ok/10 text-text hover:bg-ok/15' : TAB_OFF)}>
        {pane.kind === 'agent' ? <AgentIcon name={pane.name ?? pane.title} command={pane.command} size={15} /> : <MdTerminal size={15} className="text-accent" />}
        <span className={clsx('min-w-0 flex-1 truncate text-[12px]', active ? 'text-text' : 'text-muted')}>{pane.title}{leader && ` · ${t('pane.leader')}`}</span>
        {busy && !asking && !role?.working && <span title={t('pane.working')} className="size-1.5 shrink-0 animate-pulse rounded-full bg-ok" />}
        {pane.started && <span title={t('pane.openFor', { time: elapsed(now - pane.started) })} className="shrink-0 text-[10px] tabular-nums text-muted">{elapsed(now - pane.started)}</span>}
        {role && (
          <span title={t(role.working ? 'pane.roleWorking' : 'pane.roleIdle', { role: role.title })}
            className={clsx('flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-[10px] font-medium', role.working ? 'bg-ok/20 text-ok' : 'bg-ov/[0.07] text-muted')}>
            {role.working && <span className="size-1.5 animate-pulse rounded-full bg-ok" />}{role.title}
          </span>
        )}
        {asking && <span title={t('pane.asking')} className="shrink-0 animate-pulse rounded-full bg-danger/15 px-2 py-0.5 text-[10px] font-medium text-danger">{t('pane.askingShort')}</span>}
        {pending > 0 && <span title={t('pane.inbox', { n: pending })} className="flex shrink-0 items-center gap-0.5 rounded-full bg-accent/15 px-1.5 py-0.5 text-[10px] font-medium text-accent"><MdMailOutline size={11} />{pending}</span>}
        {pane.parentId && <span title={t('pane.openedBy', { title: parent?.title ?? pane.parentId })} className="shrink-0 rounded-full bg-accent/15 px-2 py-0.5 text-[10px] font-medium text-accent">{t('pane.subOf', { name: parent?.name ?? pane.parentId })}</span>}
        {canLead && (
          <button title={t('pane.makeLeader')} onClick={(e) => { e.stopPropagation(); void window.api.orchestra.setLeader(pane.id) }}
            className="grid size-4 place-items-center rounded text-muted transition-colors hover:bg-line hover:text-accent"><MdFlag size={12} /></button>
        )}
        <button title={t('pane.close')} onClick={(e) => { e.stopPropagation(); closePane(pane.id) }} className="grid size-3.5 place-items-center rounded text-muted transition-colors hover:bg-line hover:text-text">
          <MdClose size={10} />
        </button>
      </div>
    </>
  )
}

export function AgentsArea() {
  const t = useT()
  const panes = useStore((s) => s.panes)
  const set = useStore((s) => s.set)
  const setEditorFull = useStore((s) => s.setEditorFull)
  const project = useStore((s) => s.project)
  const recentAll = useStore((s) => s.recentProjects)
  const recent = recentAll.filter((p) => p !== project)
  const setProject = useStore((s) => s.setProject)
  const removeRecent = useStore((s) => s.removeRecentProject)
  const openOther = async (): Promise<void> => {
    const picked = await window.api.dialog.chooseFolder(project ?? undefined)
    if (picked) setProject(picked)
  }
  const activePane = useStore((s) => s.activePane)
  const current = panes.find((p) => p.id === activePane)?.id ?? panes.at(-1)?.id
  const split = useStore((s) => s.paneSplit)
  const want = useStore((s) => s.paneWant)
  const docs = useStore((s) => s.docs)
  const activeDoc = useStore((s) => s.activeDoc)
  const focus = useStore((s) => s.focus)
  // los archivos se abren como una pestaña más de esta sección: al abrir uno se ve el editor y al elegir un agente, su terminal
  const [view, setView] = useState<'agent' | 'doc'>('agent')
  const [allProjects, setAllProjects] = useState(false)          // la pantalla de inicio muestra los primeros proyectos; «Ver más» enseña el resto
  // la terminal (shell) vive en su propio panel: enfocarla no debe sacar el editor para mostrar el agente
  useEffect(() => { if (focus === 'editor') setView('doc'); else if (focus === 'pane' && panes.some((p) => p.id === activePane)) setView('agent') }, [focus, activeDoc, activePane])  // eslint-disable-line react-hooks/exhaustive-deps
  const docView = view === 'doc' && docs.some((d) => d.path === activeDoc)
  // los agentes que se ven a la vez (el activo y los de la vista dividida), en el orden de la lista; el editor, cuando se ve, ocupa todo
  const visible = docView ? [] : panes.filter((p) => p.id === current || split.includes(p.id)).map((p) => p.id)
  const shown = (id: string): boolean => visible.includes(id)
  const slots = docView ? 0 : Math.max(want - visible.length, 0)          // huecos libres de la vista dividida: piden elegir un agente
  const count = Math.max(visible.length + slots, 1)
  const cols = count <= 3 ? count : count === 4 ? 2 : 3          // hasta 3 en horizontal y 2 en vertical
  const rows = Math.ceil(count / cols)
  const multi = count > 1
  // la última fila reparte todo el ancho entre sus paneles (con 5: 3 arriba y 2 abajo, a la mitad cada uno); por eso las columnas se miden en sextos
  const units = cols === 3 ? 6 : cols
  const lastRow = count - cols * (rows - 1)
  const at = (i: number): { col: string; row: number } => {
    const row = Math.floor(i / cols), span = units / (row < rows - 1 ? cols : lastRow)
    return { col: `${(i - row * cols) * span + 1} / span ${span}`, row }
  }
  const cell = (id: string): { col: string; row: number } => { const i = visible.indexOf(id); return i < 0 ? { col: '1', row: 0 } : at(i) }

  return (
    <div className="min-h-0 min-w-0 flex-1 overflow-hidden rounded-lg border border-line bg-surface">
      {panes.length === 0 ? (
        <div className="flex h-full overflow-y-auto px-10 py-10">
          <div className="m-auto w-full max-w-[920px]">
            <h1 className="m-0 text-[26px] font-semibold text-text">Tutti</h1>
            <div className="mt-6 grid grid-cols-1 gap-x-16 gap-y-8 md:grid-cols-[1fr_1fr]">
              <div className="min-w-0">
                <h2 className="m-0 mb-3 text-[15px] font-semibold text-text">{t('pane.start')}</h2>
                <div className="flex flex-col gap-1.5">
                  <button onClick={() => setEditorFull(true)} className={LINK}><MdOutlineSmartToy size={17} className="text-accent" />{t('pane.openAgentMode')}</button>
                  <button onClick={() => void openOther()} className={LINK}><MdOutlineFolderOpen size={17} className="text-accent" />{t('pane.openProject')}</button>
                </div>

                <h2 className="m-0 mb-3 mt-8 text-[15px] font-semibold text-text">{t('pane.recent')}</h2>
                {recent.length === 0 ? (
                  <p className="m-0 text-[12px] text-muted">{t('pane.projectsEmpty')}</p>
                ) : (
                  <div className="flex flex-col gap-0.5">
                    {(allProjects ? recent : recent.slice(0, SHOWN_PROJECTS)).map((path) => (
                      <div key={path} title={path} onClick={() => setProject(path)}
                        className="group flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-1.5 transition-colors hover:bg-accent-bg">
                        <FileIcon name={path.split(/[\\/]/).filter(Boolean).pop() ?? path} project />
                        <div className="flex min-w-0 flex-1 items-baseline gap-2 text-[12px]">
                          <span className="shrink-0 text-text">{path.split(/[\\/]/).filter(Boolean).pop() ?? path}</span>
                          <span className="min-w-0 truncate text-[10px] text-muted">{path}</span>
                        </div>
                        <button title={t('pane.removeRecent')} onClick={(e) => { e.stopPropagation(); removeRecent(path) }}
                          className="grid size-5 shrink-0 place-items-center rounded text-muted opacity-0 transition-colors hover:bg-line hover:text-text group-hover:opacity-100">
                          <MdClose size={13} />
                        </button>
                      </div>
                    ))}
                    {recent.length > SHOWN_PROJECTS && (
                      <button onClick={() => setAllProjects((v) => !v)} className="mt-0.5 self-start rounded-md px-2.5 py-0.5 text-[11px] text-accent transition-colors hover:bg-accent-bg">
                        {allProjects ? t('pane.showLess') : t('pane.showMore', { n: recent.length - SHOWN_PROJECTS })}
                      </button>
                    )}
                  </div>
                )}
              </div>

              <div className="min-w-0">
                <h2 className="m-0 text-[15px] font-semibold text-text">{t('pane.terminalAgents')}</h2>
                <QuickStart />
                <h2 className="m-0 mb-3 mt-8 text-[15px] font-semibold text-text">{t('pane.shortcuts')}</h2>
                <div className="flex flex-col gap-2">
                  {([['Ctrl + Shift + N', 'pane.hintOpenAgent'], ['Ctrl + Shift + T', 'pane.hintOpenTerminal'], ['Ctrl + Shift + B', 'pane.hintHideSidebar']] as const).map(([keys, what]) => (
                    <div key={keys} className="flex items-center justify-between gap-6 text-[12px] text-muted"><span>{t(what)}</span><Kbd>{keys}</Kbd></div>
                  ))}
                </div>
              </div>
            </div>

          </div>
        </div>
      ) : (
        <div className={clsx('grid h-full min-h-0 min-w-0 overflow-hidden', multi && 'gap-0.5 bg-bar')}
          style={{ gridTemplateColumns: `repeat(${units}, minmax(0, 1fr))`, gridTemplateRows: Array.from({ length: rows }, () => 'auto minmax(0, 1fr)').join(' ') }}>
          {/* vista dividida: cada panel es una tarjeta con su pestaña; las pestañas de los agentes ocultos y las de los archivos quedan en la primera */}
          <div style={{ gridColumn: at(0).col, gridRow: 1 }} className={clsx(TAB_ROW, 'border-b border-line bg-surface', multi ? 'rounded-t-lg border-x border-t' : '')}><div className={TAB_TRACK}>
            {(multi ? panes.filter((p) => p.id === visible[0] || !shown(p.id)) : panes).map((p) => <PaneTab key={p.id} pane={p} active={shown(p.id)} />)}
            {docs.map((d) => <DocTab key={d.path} doc={d} active={docView && d.path === activeDoc} />)}
          </div></div>
          {visible.slice(1).map((id) => {
            const { col, row } = cell(id)
            return (
              <div key={id} style={{ gridColumn: col, gridRow: row * 2 + 1 }} className={clsx(TAB_ROW, 'rounded-t-lg border border-line bg-surface')}><div className={TAB_TRACK}>
                {panes.filter((p) => p.id === id).map((p) => <PaneTab key={p.id} pane={p} active />)}
              </div></div>
            )
          })}
          {Array.from({ length: slots }, (_, k) => {
            const { col, row } = at(visible.length + k)
            return (
              <Fragment key={`slot${k}`}>
                <div style={{ gridColumn: col, gridRow: row * 2 + 1 }} className="h-9 min-w-0 rounded-t-lg border border-line bg-surface" />
                <div style={{ gridColumn: col, gridRow: row * 2 + 2 }} className="flex min-h-0 min-w-0 flex-col items-center justify-center rounded-b-lg border-x border-b border-line">
                  <button onClick={() => set({ modal: 'agents' })} className="flex items-center gap-2 rounded-lg border border-line px-4 py-2 text-[12px] text-accent transition-colors hover:border-accent hover:bg-accent-bg">
                    <MdSearch size={15} /> {t('pane.chooseAgent')}
                  </button>
                </div>
              </Fragment>
            )
          })}
          {docs.length > 0 && (
            <div style={{ gridColumn: '1 / -1', gridRow: 2 }} className={clsx('flex min-h-0 min-w-0 flex-col overflow-hidden', !docView && 'invisible pointer-events-none')}><EditorArea embedded /></div>
          )}
          {panes.map((p) => {
            const { col, row } = cell(p.id)
            return (
              <div key={p.id} style={{ gridColumn: col, gridRow: row * 2 + 2 }} onMouseDown={() => useStore.getState().focusPane(p.id)}
                className={clsx('flex min-h-0 min-w-0 flex-col overflow-hidden', !shown(p.id) && 'invisible pointer-events-none', multi && shown(p.id) && 'rounded-b-lg border-x border-b border-line')}>
                <TerminalPane pane={p} active={!docView && p.id === current} />
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}

/** El panel de terminales (como el de VS Code): barra de acciones arriba a la derecha y, con varias, la lista de terminales al costado. */
export function TerminalSection() {
  const t = useT()
  const shells = useStore((s) => s.shells)
  const active = useStore((s) => s.shellActive)
  const max = useStore((s) => s.shellMax)
  const height = useStore((s) => s.shellHeight)
  const set = useStore((s) => s.set)
  const addShell = useStore((s) => s.addShell)
  const closePane = useStore((s) => s.closePane)
  const closeShells = useStore((s) => s.closeShells)
  const panelTab = useStore((s) => s.panelTab)
  const problems = useProblems()
  const tab = shells.length ? panelTab : 'problems'          // sin terminales solo hay problemas que ver
  const [menu, setMenu] = useState<{ anchor: DOMRect; kind: 'new' | 'more' } | null>(null)
  const [filter, setFilter] = useState('')
  const open = (kind: 'new' | 'more') => (e: React.MouseEvent<HTMLButtonElement>): void => {
    const r = e.currentTarget.getBoundingClientRect()
    setMenu({ kind, anchor: new DOMRect(r.left, r.bottom, 200, 0) })
  }
  const activePane = useStore((s) => s.activePane)
  // lo que corre en cada terminal (node, vim…): si es solo el shell, se queda su nombre
  const [running, setRunning] = useState<Record<string, string>>({})
  useEffect(() => {
    const ids = shells.map((s) => s.id)
    let alive = true
    const poll = (): void => { void window.api.pty.foreground(ids).then((r) => { if (alive) setRunning((prev) => (JSON.stringify(prev) === JSON.stringify(r) ? prev : r)) }) }
    poll()
    const i = setInterval(poll, 1500)
    return () => { alive = false; clearInterval(i) }
  }, [shells])
  const label = (p: { id: string; title: string }): string => { const r = running[p.id]?.split(/[\\/]/).pop()?.replace(/\.exe$/i, ''); return r || p.title }
  return (
    <div style={max ? undefined : { height }} className={clsx('flex min-h-[140px] flex-col overflow-hidden rounded-lg border border-line bg-surface', max ? 'absolute inset-0 z-10' : 'shrink-0')}>
        <div className="flex shrink-0 items-center justify-between gap-2 border-b border-line px-2 py-1">
          <div className="flex items-center divide-x divide-line overflow-hidden rounded-lg border border-line bg-ov/[0.04]">
            {(['problems', 'terminal'] as const).map((k) => (
              <button key={k} onClick={() => (k === 'terminal' && !shells.length ? void addShell() : set({ panelTab: k }))}
                className={clsx('flex items-center gap-1.5 px-2.5 py-[3px] text-[11px] transition-colors', tab === k ? 'bg-accent/20 font-medium text-accent' : 'font-light text-muted hover:bg-ov/[0.06] hover:text-text')}>
                {k === 'problems' ? t('pb.title') : t('term.title')}
                {k === 'problems' && problems.length > 0 && <span className={clsx('rounded-full px-1.5 text-[10px] leading-4', tab === k ? 'bg-accent/30' : 'bg-ov/[0.1]')}>{problems.length}</span>}
              </button>
            ))}
          </div>
          <div className="flex items-center gap-0.5">
            {tab === 'problems' && (
              <div className="relative mr-1">
                <input value={filter} onChange={(e) => setFilter(e.target.value)} placeholder={t('pb.filter')} spellCheck={false}
                  className="h-6 w-[300px] rounded-md border border-line bg-transparent pl-2 pr-7 text-[11px] font-light text-text outline-none placeholder:text-muted/70 focus:border-accent" />
                <MdFilterList size={14} className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 text-muted" />
              </div>
            )}
            {tab === 'terminal' && <><span className="flex min-w-0 items-center gap-1.5 mr-1 max-w-[140px] text-[11px] font-medium text-muted"><MdTerminal size={14} className="shrink-0" /><span className="truncate">{(() => { const sh = shells.find((x) => x.id === active) ?? shells[0]; return sh ? label(sh) : t('term.title') })()}</span></span>
            <button title={t('term.new')} onClick={() => void addShell()} className="grid size-6 place-items-center rounded text-muted transition-colors hover:bg-line hover:text-text"><MdAdd size={16} /></button>
            <button title={t('term.newOptions')} onClick={open('new')} className="grid h-6 w-4 place-items-center rounded text-muted transition-colors hover:bg-line hover:text-text"><MdKeyboardArrowDown size={14} /></button>
            <button title={t('term.moreActions')} onClick={open('more')} className="grid size-6 place-items-center rounded text-muted transition-colors hover:bg-line hover:text-text"><MdMoreHoriz size={16} /></button></>}
            <span className="mx-1 h-4 w-px bg-line" />
            <button title={max ? t('term.restore') : t('term.maximize')} onClick={() => set({ shellMax: !max })} className="grid size-6 place-items-center rounded text-muted transition-colors hover:bg-line hover:text-text">
              {max ? <MdFullscreenExit size={15} /> : <MdFullscreen size={15} />}
            </button>
            <button title={t('term.closePanel')} onClick={() => { closeShells(); set({ problemsOpen: false }) }} className="grid size-6 place-items-center rounded text-muted transition-colors hover:bg-line hover:text-text"><MdClose size={15} /></button>
          </div>
        </div>
      <div className="flex min-h-0 flex-1">
        <div className="relative min-h-0 min-w-0 flex-1">
          {tab === 'problems' && <div className="absolute inset-0 z-10 bg-surface"><ProblemsPanel filter={filter} /></div>}
          {shells.map((p) => (
            <div key={p.id} className={clsx('absolute inset-0 flex flex-col', (p.id !== active || tab === 'problems') && 'invisible pointer-events-none')}
              onMouseDown={() => useStore.getState().focusPane(p.id)}>
              <TerminalPane pane={p} active={p.id === active && activePane === p.id} />
            </div>
          ))}
        </div>
      {shells.length > 1 && tab === 'terminal' && (
        <div className="flex w-[110px] shrink-0 flex-col border-l border-line">
          {shells.map((p) => (
            <div key={p.id} onClick={() => useStore.getState().focusPane(p.id)}
              className={clsx('group relative flex cursor-pointer items-center gap-1.5 py-1 pl-3 pr-1.5 text-[11px] transition-colors before:absolute before:inset-y-0 before:left-0 before:w-[2px] before:rounded-full', p.id === active ? 'bg-ov/[0.06] text-text before:bg-accent' : 'text-muted before:bg-transparent hover:bg-ov/[0.04] hover:text-text')}>
              <MdTerminal size={13} className={clsx('shrink-0', p.id === active && 'text-accent')} />
              <span className="min-w-0 flex-1 truncate" title={label(p)}>{label(p)}</span>
              <button title={t('term.closeThis')} onClick={(e) => { e.stopPropagation(); closePane(p.id) }}
                className="grid size-4 shrink-0 place-items-center rounded opacity-0 transition-colors hover:bg-line group-hover:opacity-100"><MdDeleteOutline size={13} /></button>
            </div>
          ))}
        </div>
      )}
      </div>
      {menu && (
        <Menu width={200} anchor={menu.anchor} onClose={() => setMenu(null)} items={menu.kind === 'new'
          ? [{ label: t('term.new'), icon: <MdAdd size={15} />, onClick: () => void addShell() }]
          : [{ label: t('term.closeAll'), icon: <MdClose size={15} />, onClick: closeShells, danger: true }]} />
      )}
    </div>
  )
}

/**
 * La pantalla de inicio sin agentes abiertos: los agentes instalados a un clic, lanzar los roles del proyecto (si tiene) y las últimas sesiones
 * de este proyecto para retomarlas en su terminal.
 */
function QuickStart() {
  const t = useT()
  const set = useStore((s) => s.set)
  const project = useStore((s) => s.project)
  const agents = useStore((s) => s.agents)
  const openAgent = useStore((s) => s.openAgent)
  const [roles, setRoles] = useState(0)
  const [playing, setPlaying] = useState(false)
  const [sessions, setSessions] = useState<SessionInfo[]>([])
  const [names, setNames] = useState<Record<string, string>>({})
  useEffect(() => { if (!agents.length) void window.api.agents.detect().then((a) => set({ agents: a })) }, [])  // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!project) return
    void window.api.context.dir(project).then((dir) => window.api.fs.list(`${dir}/${ROLES_DIR}`)).then((l) => setRoles(l.filter((e) => !e.isDir).length), () => setRoles(0))
    void Promise.all([window.api.usage.collect(project, false), window.api.usage.names()]).then(([u, n]) => { setSessions(u.history); setNames(n) }).catch(() => undefined)
  }, [project])
  const now = Date.now()
  // solo las que se pueden retomar con un agente instalado
  const resumable = sessions.map((x) => ({ x, agent: agents.find((a) => a.command === x.command), args: resumeArgs(x.command, x.id) })).filter((r) => r.agent && r.args).slice(0, 4)
  const btn = 'flex min-w-0 items-center gap-2 rounded-lg border border-line px-3 py-2 text-left text-[12px] transition-colors hover:border-accent hover:bg-accent-bg'
  return (
    <div className="mt-3 flex w-full flex-col gap-4">
      <div className="grid grid-cols-2 gap-1.5">
        {agents.slice(0, 5).map((a) => (
          <button key={a.command + a.name} onClick={() => void openAgent(a)} title={a.path} className={btn}>
            <AgentIcon name={a.name} command={a.command} size={16} /><span className="truncate">{a.name}</span>
          </button>
        ))}
        <button onClick={() => set({ modal: 'agents' })} className={clsx(btn, 'text-accent')}><MdSearch size={16} className="shrink-0" /><span className="truncate">{t(agents.length ? 'pane.moreAgents' : 'pane.chooseAgent')}</span></button>
      </div>
      {roles > 0 && (
        <button onClick={() => setPlaying(true)} className="flex items-center justify-center gap-2 rounded-lg bg-ok/15 px-3 py-2 text-[12px] font-medium text-ok transition-colors hover:bg-ok/25">
          <MdPlayArrow size={16} />{t('pane.runRoles', { n: roles })}
        </button>
      )}
      {resumable.length > 0 && (
        <div className="flex flex-col gap-0.5">
          <span className="px-1 pb-1 text-[11px] font-medium uppercase tracking-wide text-muted">{t('pane.resumeTitle')}</span>
          {resumable.map(({ x, agent, args }) => (
            <button key={`${x.command}:${x.id}`} onClick={() => void openAgent(agent!, args!, { cwd: x.cwd || undefined, title: `${x.agent} · ${names[`${x.command}:${x.id}`] || x.title}` })}
              title={names[`${x.command}:${x.id}`] || x.title} className="group flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-[12px] transition-colors hover:bg-accent-bg">
              <AgentIcon name={agent!.name} command={x.command} size={14} />
              <span className="min-w-0 flex-1 truncate">{names[`${x.command}:${x.id}`] || x.title}</span>
              <span className="shrink-0 text-[10.5px] text-muted">{short(x.end, now, t('time.now'))}</span>
            </button>
          ))}
        </div>
      )}
      {playing && project && <PlayRolesDialog project={project} onClose={() => setPlaying(false)} />}
    </div>
  )
}
