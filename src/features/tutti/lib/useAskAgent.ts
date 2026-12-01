import { useCallback } from 'react'
import { useStore } from '@/store'
import { useChat } from '@/store/chat'
import type { AgentOption } from './agentTarget'

/** El destino de lo que se pide desde la pestaña Tutti: el chat integrado. */
const CHAT: AgentOption = { key: 'chat', name: 'Chat', command: 'claude' }
const OPTIONS = [CHAT]

/**
 * Pedirle algo a Claude desde la pestaña Tutti: la petición va al chat (se abre si estaba cerrado) y se envía con el modelo, el esfuerzo
 * y el modo que tenga elegidos.
 */
export function useAskAgent() {
  const toast = useStore((s) => s.toast)
  const setPicked = useCallback((_key: string): void => undefined, [])
  /** Envía la petición: al chat en «Modo agentes»; en el modo normal, a una terminal con un agente que la recibe como tarea. Devuelve su nombre. */
  const send = async (raw: string): Promise<string | null> => {
    const st = useStore.getState()
    // los prompts hablan de `.tutti/…`: si el proyecto ya usa `.agents`, se les dice esa carpeta (si no, el agente crearía una `.tutti` duplicada)
    const root = st.project ? (await window.api.context.dir(st.project).catch(() => '')).split(/[\\/]/).filter(Boolean).pop() : ''
    const prompt = root && root !== '.tutti' ? raw.replace(/\.tutti(?=\/)/g, root) : raw
    if (st.editorFull) {
      st.set({ chatOpen: true })
      useChat.getState().queue(prompt)
      return CHAT.name
    }
    const list = st.agents.length ? st.agents : await window.api.agents.detect()
    const agent = list.find((a) => a.command === 'claude') ?? list[0]
    if (!agent) return null          // quien llama avisa de que no hay agente
    await st.openAgent(agent, [], { prompt })
    return agent.name
  }
  return { options: OPTIONS, selected: CHAT as AgentOption | null, setPicked, send, toast }
}
