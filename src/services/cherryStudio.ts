import { invoke } from '@tauri-apps/api/core'
import { parseMcpJson } from './jsonParser'

// Cherry Studio validates a strict schema. Never forward manager-only metadata.
export function cherryPayload(text: string): string {
  const { servers, errors, warnings } = parseMcpJson(text)
  if (!servers.length || errors.length || warnings.length) throw new Error('Invalid MCP JSON')
  const configs = servers.map(({ name, description, transport, command }) => {
    if (transport.type === 'http') {
      return { name, description, type: 'streamableHttp', baseUrl: transport.url, headers: transport.headers }
    }
    return { name, description, type: 'stdio', command: command?.program, args: command?.args, env: command?.env }
  })
  const bytes = new TextEncoder().encode(JSON.stringify(configs))
  if (bytes.length > 12000) throw new Error('Configuration too large')
  return btoa(String.fromCharCode(...bytes))
}

export function openCherryStudio(payload: string) {
  return invoke<void>('open_cherry_studio', { payload })
}
