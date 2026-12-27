import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join, relative } from 'node:path'

const roots = ['src', 'src-tauri/src', 'src-tauri/tauri.conf.json', 'package.json', 'index.html', 'vite.config.ts']
const forbidden = [
  /millida/i,
  /launcher-storage/i,
  /api\.millida/i,
  /telemetry/i,
  /premium/i,
  /\bshop\b/i,
  /advert/i,
]
const textExtensions = new Set(['.ts', '.tsx', '.js', '.mjs', '.rs', '.json', '.html', '.css', '.toml'])
const failures = []

function visit(path) {
  const stat = statSync(path)
  if (stat.isDirectory()) {
    for (const entry of readdirSync(path)) visit(join(path, entry))
    return
  }
  if (!textExtensions.has(path.slice(path.lastIndexOf('.')))) return
  const source = readFileSync(path, 'utf8')
  for (const pattern of forbidden) {
    if (pattern.test(source)) failures.push(`${relative(process.cwd(), path)} matches ${pattern}`)
  }
}

for (const root of roots) visit(root)
if (failures.length) {
  console.error(`Clean-source check failed:\n${failures.join('\n')}`)
  process.exit(1)
}
console.log('Clean-source check passed')
