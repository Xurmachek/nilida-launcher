import { invoke } from '@tauri-apps/api/core'

export interface Profile {
  id: string
  name: string
  version: string
  loader: string
  loaderVersion: string
  gameDir: string
  javaPath: string
  ramMb: number
  nick: string
  installed: boolean
}

export interface ProfileRequest {
  name: string
  version: string
  loader: string
  loaderVersion: string
  gameDir: string
  javaPath: string
  ramMb: number
  nick: string
}

export interface MinecraftVersion {
  id: string
  type: string
  url: string
  releaseTime: string
}

export interface ModHit {
  project_id: string
  title: string
  description: string
  author: string
  downloads: number
  followers: number
  project_type?: string
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown
  }
}

export const isDesktop = () => typeof window !== 'undefined' && Boolean(window.__TAURI_INTERNALS__)

const BROWSER_PROFILES_KEY = 'nelida.profiles.v1'

function browserProfiles(): Profile[] {
  try {
    const value = JSON.parse(localStorage.getItem(BROWSER_PROFILES_KEY) || '[]') as Profile[]
    return Array.isArray(value) ? value : []
  } catch {
    return []
  }
}

function saveBrowserProfiles(profiles: Profile[]) {
  localStorage.setItem(BROWSER_PROFILES_KEY, JSON.stringify(profiles))
}

async function browserInvoke<T>(command: string, args: Record<string, unknown>): Promise<T> {
  if (command === 'list_profiles') return browserProfiles() as T
  if (command === 'create_profile') {
    const request = args.request as ProfileRequest
    const profile: Profile = {
      ...request,
      id: `browser-${Date.now()}`,
      loader: 'vanilla',
      loaderVersion: '',
      installed: false,
    }
    const profiles = browserProfiles()
    profiles.push(profile)
    saveBrowserProfiles(profiles)
    return profile as T
  }
  if (command === 'update_profile') {
    const profile = args.profile as Profile
    const profiles = browserProfiles().map((item) => (item.id === profile.id ? profile : item))
    saveBrowserProfiles(profiles)
    return profile as T
  }
  if (command === 'delete_profile') {
    const id = String(args.profileId || '')
    saveBrowserProfiles(browserProfiles().filter((profile) => profile.id !== id))
    return undefined as T
  }
  if (command === 'list_versions') {
    const response = await fetch('https://launchermeta.mojang.com/mc/game/version_manifest_v2.json')
    if (!response.ok) throw new Error(`Mojang вернул HTTP ${response.status}`)
    const data = (await response.json()) as { versions: MinecraftVersion[] }
    return data.versions as T
  }
  if (command === 'search_mods') {
    const query = String(args.query || '').trim()
    const url = new URL('https://api.modrinth.com/v2/search')
    url.searchParams.set('query', query)
    url.searchParams.set('limit', '20')
    const response = await fetch(url)
    if (!response.ok) throw new Error(`Modrinth вернул HTTP ${response.status}`)
    const data = (await response.json()) as { hits: ModHit[] }
    return data.hits as T
  }
  if (command === 'get_app_info') {
    return { name: 'Nelida Launcher', version: '1.0.0' } as T
  }
  if (command === 'list_mods') return [] as T
  throw new Error('Это действие доступно в desktop-сборке Nelida Launcher')
}

export async function call<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isDesktop()) return invoke<T>(command, args)
  return browserInvoke<T>(command, args)
}

export function errorText(error: unknown) {
  return error instanceof Error ? error.message : String(error)
}
