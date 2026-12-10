// React pieces for the new features (name dialog, UI-sound switch, "my themes" panel, FX clipboard hook).
import React, { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { FX_CLIP_EVENT, STAGE_MODE_EVENT, isStageShortcut, loadFxClip, loadSoundEnabled, loadStageMode, loadUserThemes, removeUserTheme, saveSoundEnabled, saveStageMode, saveUserThemes, upsertUserTheme } from './userFeatures'
import type { FxClip, UserTheme } from './userFeatures'

type Tr = (zh: string, ...args: (string | number | null | undefined)[]) => string

/** "?" help button + popover (rendered into .app-shell so it inherits the theme). */
export function HelpTip(props: { title?: string; lines: string[]; tr?: Tr }) {
  const [open, setOpen] = useState(false)
  const btn = useRef<HTMLButtonElement>(null)
  const pop = useRef<HTMLDivElement>(null)
  const [pos, setPos] = useState<{ x: number; y: number } | null>(null)
  const label = props.title || (props.tr ? props.tr('使用說明') : '使用說明')
  useLayoutEffect(() => {
    if (!open) { setPos(null); return }
    const b = btn.current?.getBoundingClientRect()
    const p = pop.current?.getBoundingClientRect()
    if (!b || !p) return
    const x = Math.max(8, Math.min(b.right - p.width, Math.max(8, window.innerWidth - p.width - 8)))
    let y = b.bottom + 8
    if (y + p.height > window.innerHeight - 8) y = Math.max(8, b.top - p.height - 8)
    setPos({ x, y })
  }, [open])
  useEffect(() => {
    if (!open) return
    const down = (e: MouseEvent) => { const t = e.target as Node; if (!pop.current?.contains(t) && !btn.current?.contains(t)) setOpen(false) }
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') setOpen(false) }
    const close = () => setOpen(false)
    document.addEventListener('mousedown', down, true); document.addEventListener('keydown', key); window.addEventListener('resize', close)
    return () => { document.removeEventListener('mousedown', down, true); document.removeEventListener('keydown', key); window.removeEventListener('resize', close) }
  }, [open])
  const host = (typeof document !== 'undefined' && (document.querySelector('.app-shell') as HTMLElement | null)) || document.body
  return <>
    <button ref={btn} type="button" className={`sx-help${open ? ' is-open' : ''}`} aria-label={label} aria-expanded={open} title={label} onClick={(e) => { e.preventDefault(); e.stopPropagation(); setOpen((o) => !o) }}>?</button>
    {open && createPortal(<div ref={pop} className="sx-help-pop" role="dialog" style={{ left: pos?.x ?? -9999, top: pos?.y ?? -9999, visibility: pos ? 'visible' : 'hidden' }}><strong>{label}</strong><ul>{props.lines.map((l, i) => <li key={i}>{l}</li>)}</ul></div>, host)}
  </>
}

/** Current FX clipboard; re-renders when something is copied. */
export function useFxClip(): FxClip | null {
  const [clip, setClip] = useState<FxClip | null>(() => loadFxClip())
  useEffect(() => {
    const h = () => setClip(loadFxClip())
    window.addEventListener(FX_CLIP_EVENT, h)
    return () => window.removeEventListener(FX_CLIP_EVENT, h)
  }, [])
  return clip
}

/** Small "type a name" dialog using the same look as the Kit dialogs (window.prompt is not available in the Tauri web view). */
export function NameDialog(props: { tr: Tr; eyebrow: string; title: string; initial?: string; placeholder?: string; onConfirm: (name: string) => void; onCancel: () => void }) {
  const [name, setName] = useState(props.initial || '')
  const ok = !!name.trim()
  return <div className="kit-save-modal-backdrop" onClick={props.onCancel}><div className="kit-save-modal" onClick={(e) => e.stopPropagation()}>
    <div className="eyebrow">{props.eyebrow}</div><h2>{props.title}</h2>
    <input className="kit-save-name" value={name} placeholder={props.placeholder} maxLength={40} autoFocus onChange={(e) => setName(e.target.value)}
      onKeyDown={(e) => { if (e.key === 'Enter' && ok) props.onConfirm(name.trim()); if (e.key === 'Escape') props.onCancel() }} />
    <div className="kit-save-actions"><button className="btn primary" disabled={!ok} onClick={() => props.onConfirm(name.trim())}>{props.tr('儲存')}</button><button className="btn mini" onClick={props.onCancel}>{props.tr('取消')}</button></div>
  </div></div>
}

/** UI sounds on / off. Takes effect immediately (not part of the Apply button) so it can be switched off quickly before a show. */
export function SoundToggleRow(props: { tr: Tr }) {
  const [on, setOn] = useState(() => loadSoundEnabled())
  return <div className="settings-row sound-toggle-row">
    <span className="sx-label-with-help">{props.tr('介面音效')} <HelpTip tr={props.tr} lines={[props.tr('演出時請關閉'), props.tr('舞台模式開啟時一律靜音')]} /></span>
    <input type="checkbox" role="switch" className="sx-switch" checked={on} aria-label={props.tr('介面音效')} onChange={(e) => { setOn(e.target.checked); saveSoundEnabled(e.target.checked) }} />
  </div>
}

/** SPD Pad page: “Stage mode” (UI sounds off). Click it or press S. Mounted only on that page, so the key works only there. */
export function StageModeButton(props: { tr: Tr }) {
  const [on, setOn] = useState(() => loadStageMode())
  useEffect(() => {
    const sync = () => setOn(loadStageMode())
    const key = (e: KeyboardEvent) => { if (isStageShortcut(e)) { e.preventDefault(); saveStageMode(!loadStageMode()) } }
    window.addEventListener(STAGE_MODE_EVENT, sync); window.addEventListener('keydown', key)
    return () => { window.removeEventListener(STAGE_MODE_EVENT, sync); window.removeEventListener('keydown', key) }
  }, [])
  return <button type="button" className={`btn mini stage-mode-btn${on ? ' on active' : ''}`} aria-pressed={on} title={props.tr('舞台模式：關閉所有介面音效，避免演出時發出聲音。快捷鍵 S')}
    onClick={() => saveStageMode(!on)}><span className="sx-stage-led" aria-hidden="true" />{props.tr('舞台模式')} · S</button>
}

export type ThemeValues = Omit<UserTheme, 'id' | 'name'>

/** "My themes": save the colours currently being edited under a name, re-apply or delete them later. */
export function UserThemeSection(props: { tr: Tr; current: ThemeValues; onApply: (t: ThemeValues) => void }) {
  const [list, setList] = useState<UserTheme[]>(() => loadUserThemes())
  const [name, setName] = useState('')
  const persist = (next: UserTheme[]) => { setList(next); saveUserThemes(next) }
  const c = props.current
  const active = (t: UserTheme) => t.mode === c.mode && t.bg === c.bg && t.line === c.line && t.accent === c.accent && t.gs === c.gs && t.ge === c.ge
  const save = () => { const n = name.trim(); if (!n) return; persist(upsertUserTheme(list, { name: n, ...c })); setName('') }
  return <section className="theme-panel-section theme-user-section">
    <div className="theme-panel-title">{props.tr('我的配色')}</div>
    <div className="theme-presets">
      {list.length ? list.map((t) => <span key={t.id} className="theme-user-item">
        <button type="button" className={`theme-preset ${active(t) ? 'active' : ''}`} title={t.name} onClick={() => props.onApply(t)}>
          <span className="theme-user-swatch" style={{ background: `linear-gradient(135deg, ${t.gs} 0 50%, ${t.ge} 50% 100%)`, borderColor: t.line }} aria-hidden="true" />{t.name}
        </button>
        <button type="button" className="theme-user-del" title={props.tr('刪除')} aria-label={`${props.tr('刪除')} ${t.name}`} onClick={() => persist(removeUserTheme(list, t.id))}>✕</button>
      </span>) : <span className="theme-user-empty">{props.tr('尚未儲存任何配色')}</span>}
    </div>
    <div className="theme-user-save">
      <input value={name} maxLength={40} placeholder={props.tr('主題名稱')} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === 'Enter') save() }} />
      <button type="button" className="btn mini" disabled={!name.trim()} onClick={save}>{props.tr('儲存目前配色')}</button>
    </div>
  </section>
}
