import test from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

const packageJson = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'))
const tauri = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8')

test('product branding is Nelida Launcher', () => {
  assert.equal(packageJson.name, 'nelida-launcher')
  assert.equal(tauri.productName, 'Nelida Launcher')
  assert.equal(tauri.app.windows[0].title, 'Nelida Launcher')
  assert.match(html, /<title>Nelida Launcher<\/title>/)
  assert.match(html, /nelida-logo\.svg/)
})

test('desktop configuration has no updater or remote launcher endpoints', () => {
  assert.equal(tauri.bundle.createUpdaterArtifacts, false)
  assert.equal(tauri.plugins, undefined)
  const serialized = JSON.stringify(tauri)
  assert.doesNotMatch(serialized, /millida|launcher-storage|api\.millida/i)
})
