import { useEffect, useState } from 'react'
import type { FormEvent } from 'react'
import {
  call,
  errorText,
  isDesktop,
  type MinecraftVersion,
  type ModHit,
  type Profile,
  type ProfileRequest,
} from './lib/bridge'

 type Tab = 'games' | 'mods' | 'settings'
 type Notice = { kind: 'ok' | 'error'; text: string } | null
 type IconName = 'game' | 'mod' | 'settings' | 'play' | 'stop' | 'folder' | 'plus' | 'search' | 'trash' | 'download' | 'refresh'

const initialForm: ProfileRequest = {
  name: 'Моя сборка',
  version: '',
  loader: 'vanilla',
  loaderVersion: '',
  gameDir: '',
  javaPath: '',
  ramMb: 4096,
  nick: 'Player',
}

function Icon({ name }: { name: IconName }) {
  const paths: Record<IconName, string> = {
    game: 'M4 5h16v14H4zM8 9h8M8 13h5',
    mod: 'M12 3l2.2 4.5L19 8l-3.5 3.4.8 4.8L12 14l-4.3 2.2.8-4.8L5 8l4.8-.5z',
    settings: 'M12 8a4 4 0 100 8 4 4 0 000-8zm9 4l-2-1-.7-1.4.8-2L16.8 6l-2 .8L13.4 5H10l-.4 2.8-2-.8-2 1.4.8 2L3.7 11v2l2 1 .7 1.4-.8 2 2 1.4 2-.8.4 2.8h3.4l.4-2.8 2 .8 2-1.4-.8-2 2-1z',
    play: 'M8 5l11 7-11 7z',
    stop: 'M7 7h10v10H7z',
    folder: 'M3 6h7l2 2h9v11H3z',
    plus: 'M12 5v14M5 12h14',
    search: 'M10.5 4a6.5 6.5 0 105.6 9.9L21 21l-1.4-1.4A6.5 6.5 0 0010.5 4z',
    trash: 'M5 7h14M9 7V4h6v3m-8 0l1 13h8l1-13M10 11v5m4-5v5',
    download: 'M12 3v12m-5-5l5 5 5-5M4 20h16',
    refresh: 'M20 11a8 8 0 10-2.3 6M20 4v7h-7',
  }
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true">
      <path d={paths[name]} />
    </svg>
  )
}

function formatNumber(value: number) {
  return new Intl.NumberFormat('ru-RU', { notation: 'compact' }).format(value || 0)
}

export default function App() {
  const [tab, setTab] = useState<Tab>('games')
  const [profiles, setProfiles] = useState<Profile[]>([])
  const [selectedId, setSelectedId] = useState('')
  const [draft, setDraft] = useState<Profile | null>(null)
  const [versions, setVersions] = useState<MinecraftVersion[]>([])
  const [form, setForm] = useState<ProfileRequest>(initialForm)
  const [busy, setBusy] = useState<string | null>(null)
  const [notice, setNotice] = useState<Notice>(null)
  const [query, setQuery] = useState('')
  const [hits, setHits] = useState<ModHit[]>([])
  const [mods, setMods] = useState<string[]>([])
  const [loading, setLoading] = useState(true)

  const selected = profiles.find((profile) => profile.id === selectedId) || null
  const releaseVersions = versions.filter((version) => version.type === 'release')
  const versionChoices = releaseVersions.length ? releaseVersions : versions

  useEffect(() => {
    let active = true
    void call<Profile[]>('list_profiles')
      .then((items) => {
        if (!active) return
        setProfiles(items)
        setSelectedId((current) => current || items[0]?.id || '')
      })
      .catch((error) => active && setNotice({ kind: 'error', text: errorText(error) }))
      .finally(() => active && setLoading(false))
    void call<MinecraftVersion[]>('list_versions')
      .then((items) => {
        if (!active) return
        setVersions(items)
        setForm((current) => ({
          ...current,
          version: current.version || (items.find((item) => item.type === 'release') || items[0])?.id || '',
        }))
      })
      .catch((error) => active && setNotice({ kind: 'error', text: `Не удалось получить версии Minecraft: ${errorText(error)}` }))
    return () => {
      active = false
    }
  }, [])

  useEffect(() => {
    setDraft(selected ? { ...selected } : null)
  }, [selectedId, profiles])

  useEffect(() => {
    if (tab !== 'mods' || !selectedId) {
      setMods([])
      return
    }
    void call<string[]>('list_mods', { profileId: selectedId })
      .then(setMods)
      .catch((error) => setNotice({ kind: 'error', text: errorText(error) }))
  }, [selectedId, tab])

  const refreshProfiles = async (preferredId?: string) => {
    const items = await call<Profile[]>('list_profiles')
    setProfiles(items)
    setSelectedId((current) => {
      if (preferredId) return preferredId
      return items.some((item) => item.id === current) ? current : items[0]?.id || ''
    })
  }

  const perform = async (key: string, action: () => Promise<string | void>) => {
    setBusy(key)
    setNotice(null)
    try {
      const message = await action()
      if (message) setNotice({ kind: 'ok', text: message })
    } catch (error) {
      setNotice({ kind: 'error', text: errorText(error) })
    } finally {
      setBusy(null)
    }
  }

  const create = async (event: FormEvent) => {
    event.preventDefault()
    if (!form.version) {
      setNotice({ kind: 'error', text: 'Выберите версию Minecraft' })
      return
    }
    await perform('create', async () => {
      const profile = await call<Profile>('create_profile', { request: { ...form, ramMb: Number(form.ramMb) } })
      await refreshProfiles(profile.id)
      return `Сборка «${profile.name}» создана`
    })
  }

  const install = async (profile: Profile | null = selected) => {
    if (!profile) return
    await perform(`install-${profile.id}`, async () => {
      const message = await call<string>('install_version', { profileId: profile.id })
      await refreshProfiles(profile.id)
      return message
    })
  }

  const launch = async (profile: Profile | null = selected) => {
    if (!profile) return
    await perform(`launch-${profile.id}`, () => call<string>('launch_profile', { profileId: profile.id }))
  }

  const stop = async (profile: Profile | null = selected) => {
    if (!profile) return
    await perform(`stop-${profile.id}`, async () => {
      await call<void>('stop_game', { profileId: profile.id })
      return 'Игра остановлена'
    })
  }

  const openFolder = async (modsFolder = false, profile: Profile | null = selected) => {
    if (!profile) return
    await perform(`open-${profile.id}`, () =>
      call<void>('open_profile_folder', { profileId: profile.id, mods: modsFolder }),
    )
  }

  const removeProfile = async () => {
    if (!selected || !window.confirm(`Удалить запись «${selected.name}»? Файлы и миры останутся на диске.`)) return
    await perform(`delete-${selected.id}`, async () => {
      await call<void>('delete_profile', { profileId: selected.id })
      await refreshProfiles()
      return 'Запись удалена, файлы сохранены'
    })
  }

  const saveSettings = async (event: FormEvent) => {
    event.preventDefault()
    if (!draft) return
    await perform('settings', async () => {
      const profile = await call<Profile>('update_profile', { profile: { ...draft, ramMb: Number(draft.ramMb) } })
      await refreshProfiles(profile.id)
      return 'Настройки сохранены'
    })
  }

  const search = async (event: FormEvent) => {
    event.preventDefault()
    if (!query.trim()) return
    setBusy('search')
    setNotice(null)
    try {
      setHits(await call<ModHit[]>('search_mods', { query }))
    } catch (error) {
      setNotice({ kind: 'error', text: errorText(error) })
    } finally {
      setBusy(null)
    }
  }

  const installMod = async (hit: ModHit) => {
    if (!selected) return
    await perform(`mod-${hit.project_id}`, async () => {
      const file = await call<string>('install_mod', { profileId: selected.id, projectId: hit.project_id })
      setMods(await call<string[]>('list_mods', { profileId: selected.id }))
      return `Мод ${file} установлен`
    })
  }

  const removeMod = async (file: string) => {
    if (!selected) return
    await perform(`remove-${file}`, async () => {
      await call<void>('delete_mod', { profileId: selected.id, fileName: file })
      setMods(await call<string[]>('list_mods', { profileId: selected.id }))
      return 'Мод удалён'
    })
  }

  const reloadVersions = async () => {
    await perform('versions', async () => {
      const items = await call<MinecraftVersion[]>('list_versions')
      setVersions(items)
      setForm((current) => ({ ...current, version: current.version || items[0]?.id || '' }))
      return 'Список версий обновлён'
    })
  }

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="brand">
          <img src="/nelida-logo.svg" alt="Nelida Launcher" />
          <div><strong>NELIDA</strong><span>LAUNCHER</span></div>
        </div>
        <nav className="main-nav" aria-label="Основная навигация">
          <button className={tab === 'games' ? 'active' : ''} onClick={() => setTab('games')}><Icon name="game" />Сборки</button>
          <button className={tab === 'mods' ? 'active' : ''} onClick={() => setTab('mods')}><Icon name="mod" />Моды</button>
          <button className={tab === 'settings' ? 'active' : ''} onClick={() => setTab('settings')}><Icon name="settings" />Настройки</button>
        </nav>
        <span className="local-badge"><i />Локально</span>
      </header>

      <main className="content">
        {notice ? <div className={`notice ${notice.kind}`} role={notice.kind === 'error' ? 'alert' : 'status'}>{notice.text}<button onClick={() => setNotice(null)} aria-label="Закрыть">×</button></div> : null}

        {tab === 'games' ? (
          <>
            <section className="hero">
              <div><p className="eyebrow">VANILLA · LOCAL · YOURS</p><h1>Ваши миры.<br /><em>Без лишнего.</em></h1><p>Создавайте сборки, устанавливайте Minecraft и запускайте их из одного места.</p></div>
              <div className="hero-art"><img src="/nelida-logo.svg" alt="" /><span>NELIDA<br />LAUNCHER</span></div>
            </section>
            <div className="section-heading"><div><h2>Мои сборки</h2><p>{profiles.length} {profiles.length === 1 ? 'сборка' : 'сборок'} на этом компьютере</p></div><button className="button secondary" onClick={() => void reloadVersions()} disabled={busy === 'versions'}><Icon name="refresh" />Обновить версии</button></div>
            {loading ? <div className="empty-state">Загружаем ваши сборки…</div> : profiles.length === 0 ? <div className="empty-state"><Icon name="game" /><h3>Пока пусто</h3><p>Создайте первую сборку в форме ниже.</p></div> : (
              <div className="profile-grid">
                {profiles.map((profile) => (
                  <article key={profile.id} className={`profile-card ${profile.id === selectedId ? 'selected' : ''}`} onClick={() => setSelectedId(profile.id)}>
                    <div className="profile-card-top"><span className="profile-icon"><Icon name="game" /></span><span className={`status ${profile.installed ? 'ready' : ''}`}>{profile.installed ? 'Готово' : 'Нужна установка'}</span></div>
                    <h3>{profile.name}</h3><p>Minecraft {profile.version} · {profile.ramMb} МБ</p>
                    <div className="card-actions"><button className="button primary small" disabled={!profile.installed || busy !== null} onClick={(event) => { event.stopPropagation(); setSelectedId(profile.id); void launch(profile) }}><Icon name="play" />Играть</button><button className="button ghost small" disabled={busy !== null} onClick={(event) => { event.stopPropagation(); setSelectedId(profile.id); void install(profile) }}><Icon name="download" />Установить</button><button className="button ghost small" disabled={!profile.installed || busy !== null} onClick={(event) => { event.stopPropagation(); setSelectedId(profile.id); void stop(profile) }}><Icon name="stop" />Стоп</button><button className="icon-button" title="Открыть папку" onClick={(event) => { event.stopPropagation(); setSelectedId(profile.id); void openFolder(false, profile) }}><Icon name="folder" /></button></div>
                  </article>
                ))}
              </div>
            )}
            <section className="create-panel">
              <div className="panel-title"><span><Icon name="plus" /></span><div><h2>Новая сборка</h2><p>Vanilla · офлайн-никнейм</p></div></div>
              <form onSubmit={create} className="form-grid">
                <label>Название<input value={form.name} onChange={(event) => setForm({ ...form, name: event.target.value })} required maxLength={80} /></label>
                <label>Версия Minecraft<select value={form.version} onChange={(event) => setForm({ ...form, version: event.target.value })} required><option value="" disabled>Выберите версию</option>{versionChoices.map((version) => <option key={version.id} value={version.id}>{version.id}{version.type !== 'release' ? ` · ${version.type}` : ''}</option>)}</select></label>
                <label>Никнейм<input value={form.nick} onChange={(event) => setForm({ ...form, nick: event.target.value })} required pattern="[A-Za-z0-9_]{1,16}" /></label>
                <label>Память, МБ<input type="number" min="512" max="65536" step="512" value={form.ramMb} onChange={(event) => setForm({ ...form, ramMb: Number(event.target.value) })} required /></label>
                <label className="wide">Каталог игры <span>необязательно</span><input value={form.gameDir} onChange={(event) => setForm({ ...form, gameDir: event.target.value })} placeholder="Автоматически в каталоге данных" /></label>
                <label className="wide">Путь к Java <span>необязательно</span><input value={form.javaPath} onChange={(event) => setForm({ ...form, javaPath: event.target.value })} placeholder="java (из PATH)" /></label>
                <button className="button primary submit" disabled={busy === 'create' || !versionChoices.length}>{busy === 'create' ? 'Создаём…' : <><Icon name="plus" />Создать сборку</>}</button>
              </form>
            </section>
          </>
        ) : null}

        {tab === 'mods' ? (
          <section className="page-section">
            <div className="section-heading"><div><p className="eyebrow">MODRINTH</p><h1>Моды для вашей сборки</h1><p>Поиск и установка напрямую из официального каталога Modrinth.</p></div></div>
            {!selected ? <div className="empty-state"><Icon name="mod" /><h3>Сначала выберите сборку</h3><p>Вернитесь в раздел «Сборки» и создайте профиль.</p><button className="button primary" onClick={() => setTab('games')}>К сборкам</button></div> : <>
              <div className="selected-strip"><span>Установка в</span><strong>{selected.name}</strong><span>Minecraft {selected.version}</span><button className="button ghost small" onClick={() => void openFolder(true, selected)}><Icon name="folder" />Открыть mods</button></div>
              <form className="search-form" onSubmit={search}><Icon name="search" /><input value={query} onChange={(event) => setQuery(event.target.value)} placeholder="Например, Sodium или Just Enough Items" aria-label="Поиск модов" /><button className="button primary" disabled={busy === 'search' || !query.trim()}>{busy === 'search' ? 'Ищем…' : 'Найти'}</button></form>
              {hits.length ? <div className="mod-results">{hits.map((hit) => <article className="mod-card" key={hit.project_id}><div className="mod-avatar">{hit.title.slice(0, 1).toUpperCase()}</div><div className="mod-info"><div className="mod-title"><h3>{hit.title}</h3>{hit.project_type ? <span>{hit.project_type}</span> : null}</div><p>{hit.description || 'Без описания'}</p><div className="mod-meta"><span>by {hit.author || 'неизвестен'}</span><span>↓ {formatNumber(hit.downloads)}</span><span>♥ {formatNumber(hit.followers)}</span></div></div><button className="button secondary small" disabled={busy !== null} onClick={() => void installMod(hit)}><Icon name="download" />Установить</button></article>)}</div> : <div className="empty-state compact"><Icon name="search" /><h3>Найдите свой мод</h3><p>Введите название и нажмите «Найти».</p></div>}
              <div className="section-heading local-mods"><div><h2>Установленные моды</h2><p>Файлы хранятся в папке mods выбранной сборки</p></div></div>
              {mods.length ? <div className="file-list">{mods.map((file) => <div className="file-row" key={file}><span className="file-icon"><Icon name="mod" /></span><span>{file}</span><button className="icon-button danger" title="Удалить мод" onClick={() => void removeMod(file)}><Icon name="trash" /></button></div>)}</div> : <div className="empty-state compact"><p>В этой сборке пока нет модов.</p></div>}
            </>}
          </section>
        ) : null}

        {tab === 'settings' ? (
          <section className="page-section settings-page">
            <div className="section-heading"><div><p className="eyebrow">PREFERENCES</p><h1>Настройки</h1><p>Параметры выбранной сборки и приватность launcher.</p></div></div>
            {!draft ? <div className="empty-state"><Icon name="settings" /><h3>Выберите сборку</h3><p>Настройки появятся после создания профиля.</p><button className="button primary" onClick={() => setTab('games')}>К сборкам</button></div> : <div className="settings-layout">
              <form className="settings-form" onSubmit={saveSettings}>
                <h2>Сборка: {draft.name}</h2>
                <label>Никнейм<input value={draft.nick} onChange={(event) => setDraft({ ...draft, nick: event.target.value })} required pattern="[A-Za-z0-9_]{1,16}" /></label>
                <label>Объём памяти, МБ<input type="number" min="512" max="65536" step="512" value={draft.ramMb} onChange={(event) => setDraft({ ...draft, ramMb: Number(event.target.value) })} required /></label>
                <label>Каталог игры<input value={draft.gameDir} onChange={(event) => setDraft({ ...draft, gameDir: event.target.value })} required /></label>
                <label>Путь к Java<input value={draft.javaPath} onChange={(event) => setDraft({ ...draft, javaPath: event.target.value })} placeholder="java (из PATH)" /></label>
                <div className="form-actions"><button className="button primary" disabled={busy === 'settings'}>{busy === 'settings' ? 'Сохраняем…' : 'Сохранить настройки'}</button><button type="button" className="button danger ghost" onClick={() => void removeProfile()}><Icon name="trash" />Удалить запись</button></div>
              </form>
              <aside className="privacy-card"><span className="privacy-icon">✓</span><h2>Приватность по умолчанию</h2><p>Никакой рекламы, платных разделов, аккаунтов launcher или отправки статистики.</p><ul><li>Файлы остаются на вашем компьютере</li><li>Запросы идут только к Mojang и Modrinth</li><li>Удаление записи не удаляет миры</li></ul><div className="version-box"><span>Версия</span><strong>1.0.0</strong><span>Режим</span><strong>{isDesktop() ? 'Desktop' : 'Предпросмотр'}</strong></div></aside>
            </div>}
          </section>
        ) : null}
      </main>
      <footer><span>Nelida Launcher · открытый исходный код · GPL-3.0</span><span>Не связан с Mojang или Microsoft</span></footer>
    </div>
  )
}
