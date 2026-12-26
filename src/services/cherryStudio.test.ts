import { expect, it } from 'vitest'
import { cherryPayload } from './cherryStudio'
import { parseMcpJson } from './jsonParser'

it('round trips Unicode, stdio and HTTP via the strict Cherry Studio schema', () => {
  const payload = cherryPayload(JSON.stringify({ mcpServers: {
    本地: { command: 'node', args: ['入口.js'], env: { KEY: '值' }, homepage: 'omit' },
    remote: { url: 'https://example.org/mcp', headers: { Test: 'value' } },
  }}))
  const json = new TextDecoder().decode(Uint8Array.from(atob(payload), c => c.charCodeAt(0)))
  expect(JSON.parse(json)).toEqual([
    { name: '本地', type: 'stdio', command: 'node', args: ['入口.js'], env: { KEY: '值' } },
    { name: 'remote', type: 'streamableHttp', baseUrl: 'https://example.org/mcp', headers: { Test: 'value' } },
  ])
  expect(parseMcpJson(json).servers[1].transport.url).toBe('https://example.org/mcp')
})

it('rejects duplicates, oversized and partially invalid batches', () => {
  expect(() => cherryPayload('[{"name":"a","command":"x"},{"name":"a","command":"y"}]')).toThrow()
  expect(() => cherryPayload(JSON.stringify({ command: 'x'.repeat(12000) }))).toThrow()
  expect(() => cherryPayload('{"mcpServers":{"ok":{"command":"node"},"bad":{}}}')).toThrow()
})
