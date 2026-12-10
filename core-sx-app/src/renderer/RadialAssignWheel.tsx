import React, { useEffect, useMemo, useRef, useState } from 'react'
import { createPortal } from 'react-dom'

export interface RadialPadSlotInfo {
  label: string
  mainName?: string
  subName?: string
  isControl?: boolean
}

export interface RadialHoverTarget {
  padIndex: number
  layer: 'main' | 'sub'
}

export type RadialRingOrder = 'main-inner' | 'sub-inner'

export interface PointerDragState<T extends { name: string; path: string }> {
  file: T
  pointer: { x: number; y: number }
}

/** Pointer-driven drag starter (8px threshold) that avoids WKWebView HTML5 NSDraggingSession quirks. */
export function usePointerAudioDrag<T extends { name: string; path: string }>() {
  const [dragState, setDragState] = useState<PointerDragState<T> | null>(null)
  const suppressClickRef = useRef(false)

  const beginPointerDrag = (e: React.PointerEvent, file: T) => {
    if (e.button !== 0) return
    if ((e.target as HTMLElement | null)?.closest('button')) return
    document.body.classList.add('sx-audio-dragging')
    window.getSelection()?.removeAllRanges()
    const startX = e.clientX
    const startY = e.clientY
    const cleanup = (keepDraggingClass = false) => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onEnd)
      window.removeEventListener('pointercancel', onEnd)
      if (!keepDraggingClass) document.body.classList.remove('sx-audio-dragging')
    }
    const onMove = (mv: PointerEvent) => {
      if (Math.hypot(mv.clientX - startX, mv.clientY - startY) < 8) return
      cleanup(true)
      window.getSelection()?.removeAllRanges()
      suppressClickRef.current = true
      window.setTimeout(() => { suppressClickRef.current = false }, 220)
      setDragState({ file, pointer: { x: mv.clientX, y: mv.clientY } })
    }
    const onEnd = () => cleanup(false)
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onEnd, { once: true })
    window.addEventListener('pointercancel', onEnd, { once: true })
  }

  const consumeSuppressedClick = () => {
    if (!suppressClickRef.current) return false
    suppressClickRef.current = false
    return true
  }

  return { dragState, setDragState, beginPointerDrag, consumeSuppressedClick }
}

const CX = 220
const CY = 220
const HUB_R = 52
const INNER_R0 = 56
const INNER_R1 = 123
const OUTER_R0 = 128
const OUTER_R1 = 206
const SECTOR_COUNT = 10
const SECTOR_DEG = 360 / SECTOR_COUNT
const GAP_DEG = 2.2

function polar(r: number, degClockwiseFromTop: number): [number, number] {
  const rad = ((degClockwiseFromTop - 90) * Math.PI) / 180
  return [CX + r * Math.cos(rad), CY + r * Math.sin(rad)]
}

function annularSectorPath(r0: number, r1: number, aStart: number, aEnd: number): string {
  const [x1, y1] = polar(r1, aStart)
  const [x2, y2] = polar(r1, aEnd)
  const [x3, y3] = polar(r0, aEnd)
  const [x4, y4] = polar(r0, aStart)
  const largeArc = aEnd - aStart > 180 ? 1 : 0
  return [
    `M ${x1.toFixed(2)} ${y1.toFixed(2)}`,
    `A ${r1} ${r1} 0 ${largeArc} 1 ${x2.toFixed(2)} ${y2.toFixed(2)}`,
    `L ${x3.toFixed(2)} ${y3.toFixed(2)}`,
    `A ${r0} ${r0} 0 ${largeArc} 0 ${x4.toFixed(2)} ${y4.toFixed(2)}`,
    'Z',
  ].join(' ')
}

/** Hit-test wheel coordinates in SVG space (440x440 viewBox) into (padIndex, layer) or null in hub/outside. */
export function resolveRadialHit(dx: number, dy: number, ringOrder: RadialRingOrder = 'main-inner'): RadialHoverTarget | null {
  const dist = Math.hypot(dx, dy)
  if (dist < INNER_R0 - 2 || dist > OUTER_R1 + 24) return null
  const isInner = dist <= (INNER_R1 + OUTER_R0) / 2
  const layer: 'main' | 'sub' = ringOrder === 'sub-inner' ? (isInner ? 'sub' : 'main') : (isInner ? 'main' : 'sub')
  const deg = ((Math.atan2(dy, dx) * 180) / Math.PI + 90 + 360) % 360
  const padIndex = Math.floor(((deg + SECTOR_DEG / 2) % 360) / SECTOR_DEG) % SECTOR_COUNT
  return { padIndex, layer }
}

export function RadialAssignWheel(props: {
  file: { name: string; path: string }
  initialPointer?: { x: number; y: number } | null
  ringOrder?: RadialRingOrder
  pads: RadialPadSlotInfo[]
  tr: (text: string, ...args: unknown[]) => string
  onAssign: (padIndex: number, layer: 'main' | 'sub') => void
  onCancel: () => void
}) {
  const ringOrder: RadialRingOrder = props.ringOrder === 'sub-inner' ? 'sub-inner' : 'main-inner'
  const innerLayer: 'main' | 'sub' = ringOrder === 'sub-inner' ? 'sub' : 'main'
  const outerLayer: 'main' | 'sub' = ringOrder === 'sub-inner' ? 'main' : 'sub'
  const svgRef = useRef<SVGSVGElement | null>(null)
  const [hover, setHover] = useState<RadialHoverTarget | null>(null)
  const [pointerPos, setPointerPos] = useState<{ x: number; y: number } | null>(props.initialPointer ?? null)
  const hoverRef = useRef<RadialHoverTarget | null>(null)

  // Spawn centered at cursor when dragged, clamped softly so all 10 sectors stay inside viewport.
  const shellCenter = useMemo(() => {
    const vw = typeof window !== 'undefined' ? window.innerWidth : 1280
    const vh = typeof window !== 'undefined' ? window.innerHeight : 800
    const half = Math.min(380, vw * 0.86) / 2
    const padX = half + 14
    const padTop = half + 40
    const padBottom = half + 14
    const ax = props.initialPointer?.x ?? vw / 2
    const ay = props.initialPointer?.y ?? vh / 2
    return {
      x: Math.max(padX, Math.min(vw - padX, ax)),
      y: Math.max(padTop, Math.min(vh - padBottom, ay)),
    }
  }, [props.file.path])

  const updateFromClient = (clientX: number, clientY: number): RadialHoverTarget | null => {
    const svg = svgRef.current
    if (!svg) return null
    const rect = svg.getBoundingClientRect()
    if (rect.width <= 0 || rect.height <= 0) return null
    const scale = 440 / rect.width
    const dx = (clientX - (rect.left + rect.width / 2)) * scale
    const dy = (clientY - (rect.top + rect.height / 2)) * scale
    const hit = resolveRadialHit(dx, dy, ringOrder)
    hoverRef.current = hit
    setHover((prev) => (prev?.padIndex === hit?.padIndex && prev?.layer === hit?.layer ? prev : hit))
    return hit
  }

  useEffect(() => {
    document.body.classList.add('sx-audio-dragging')
    window.getSelection()?.removeAllRanges()
    if (props.initialPointer) {
      updateFromClient(props.initialPointer.x, props.initialPointer.y)
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') props.onCancel()
    }
    const onDragEnd = () => props.onCancel()
    const onPointerMove = (e: PointerEvent) => {
      setPointerPos({ x: e.clientX, y: e.clientY })
      updateFromClient(e.clientX, e.clientY)
    }
    const onPointerUp = (e: PointerEvent) => {
      const hit = updateFromClient(e.clientX, e.clientY) || hoverRef.current
      if (hit) props.onAssign(hit.padIndex, hit.layer)
      props.onCancel()
    }
    window.addEventListener('keydown', onKey)
    window.addEventListener('dragend', onDragEnd)
    window.addEventListener('pointermove', onPointerMove)
    window.addEventListener('pointerup', onPointerUp, { once: true })
    window.addEventListener('pointercancel', props.onCancel, { once: true })
    return () => {
      document.body.classList.remove('sx-audio-dragging')
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('dragend', onDragEnd)
      window.removeEventListener('pointermove', onPointerMove)
      window.removeEventListener('pointerup', onPointerUp)
      window.removeEventListener('pointercancel', props.onCancel)
    }
  }, [props.onCancel, ringOrder])

  const hoveredSlot = hover ? props.pads[hover.padIndex] : null
  const existingName = hover && hoveredSlot ? (hover.layer === 'main' ? hoveredSlot.mainName : hoveredSlot.subName) : undefined

  const host = typeof document !== 'undefined' ? document.querySelector('#root .app-shell') || document.body : null
  const wheelNode = (
    <div
      className="sx-radial-backdrop"
      role="dialog"
      aria-label={props.tr('快速指派音檔輪盤')}
      onDragOver={(e) => {
        e.preventDefault()
        e.dataTransfer.dropEffect = 'copy'
        updateFromClient(e.clientX, e.clientY)
      }}
      onDrop={(e) => {
        e.preventDefault()
        e.stopPropagation()
        const hit = updateFromClient(e.clientX, e.clientY) || hoverRef.current
        if (hit) props.onAssign(hit.padIndex, hit.layer)
        props.onCancel()
      }}
      onClick={() => props.onCancel()}
    >
      <div className="sx-radial-shell" style={{ left: shellCenter.x, top: shellCenter.y }}>
        <div className="sx-radial-legend">
          <span className={`is-${innerLayer}`}>{props.tr('內圈')} {innerLayer.toUpperCase()}</span>
          <span className={`is-${outerLayer}`}>{props.tr('外圈')} {outerLayer.toUpperCase()}</span>
          <span className="is-file">{props.file.name}</span>
        </div>

        <svg ref={svgRef} className="sx-radial-svg" viewBox="0 0 440 440" aria-hidden="true">
          <circle cx={CX} cy={CY} r={OUTER_R1 + 6} className="sx-radial-outer-halo" />
          <circle cx={CX} cy={CY} r={(INNER_R1 + OUTER_R0) / 2} className="sx-radial-divider" />

          {Array.from({ length: SECTOR_COUNT }, (_, i) => {
            const pad = props.pads[i] || { label: i === 9 ? 'KICK' : `PAD ${i + 1}` }
            const shortLabel = i === 9 ? 'KICK' : `P${i + 1}`
            const centerDeg = i * SECTOR_DEG
            const a0 = centerDeg - SECTOR_DEG / 2 + GAP_DEG / 2
            const a1 = centerDeg + SECTOR_DEG / 2 - GAP_DEG / 2
            const isInnerHot = hover?.padIndex === i && hover.layer === innerLayer
            const isOuterHot = hover?.padIndex === i && hover.layer === outerLayer
            const isPadHot = isInnerHot || isOuterHot
            const innerWave = innerLayer === 'main' ? pad.mainName : pad.subName
            const outerWave = outerLayer === 'main' ? pad.mainName : pad.subName
            const [ix, iy] = polar((INNER_R0 + INNER_R1) / 2, centerDeg)
            const [ox, oy] = polar((OUTER_R0 + OUTER_R1) / 2, centerDeg)
            return (
              <g key={i} className={`sx-radial-sector${isPadHot ? ' is-pad-hot' : ''}`}>
                <path
                  d={annularSectorPath(OUTER_R0, OUTER_R1, a0, a1)}
                  className={`sx-radial-wedge is-${outerLayer}${isOuterHot ? ' is-active' : ''}${outerWave ? ' has-wave' : ''}`}
                />
                <path
                  d={annularSectorPath(INNER_R0, INNER_R1, a0, a1)}
                  className={`sx-radial-wedge is-${innerLayer}${isInnerHot ? ' is-active' : ''}${innerWave ? ' has-wave' : ''}`}
                />
                <text x={ox} y={oy - 5} className={`sx-radial-txt is-outer-pad${isOuterHot ? ' is-active' : ''}`}>
                  {shortLabel}
                </text>
                <text x={ox} y={oy + 10} className={`sx-radial-txt is-layer-tag${isOuterHot ? ' is-active' : ''}`}>
                  {outerWave ? `${outerLayer === 'main' ? 'M' : 'S'} •` : outerLayer.toUpperCase()}
                </text>
                <text x={ix} y={iy - 4} className={`sx-radial-txt is-inner-pad${isInnerHot ? ' is-active' : ''}`}>
                  {shortLabel}
                </text>
                <text x={ix} y={iy + 9} className={`sx-radial-txt is-layer-tag${isInnerHot ? ' is-active' : ''}`}>
                  {innerWave ? `${innerLayer === 'main' ? 'M' : 'S'} •` : innerLayer.toUpperCase()}
                </text>
              </g>
            )
          })}

          <circle cx={CX} cy={CY} r={HUB_R} className={`sx-radial-hub${hover ? ' is-armed' : ''}`} />
        </svg>

        <div className="sx-radial-hub-label">
          {hover && hoveredSlot ? (
            <>
              <span className={`sx-radial-hub-badge is-${hover.layer}`}>{hover.layer.toUpperCase()}</span>
              <strong>{hoveredSlot.label}</strong>
              <small>{existingName ? `${props.tr('取代')}：${existingName}` : props.tr('放開指派')}</small>
            </>
          ) : (
            <>
              <strong>{props.tr('取消')}</strong>
              <small>{props.tr('移至輪盤選擇')}</small>
            </>
          )}
        </div>
      </div>
      {pointerPos && (
        <div className="sx-radial-drag-pill" style={{ left: pointerPos.x + 14, top: pointerPos.y - 12 }}>
          <span>♫</span>
          <strong>{props.file.name}</strong>
          {hover && hoveredSlot && <em>{hoveredSlot.label} · {hover.layer.toUpperCase()}</em>}
        </div>
      )}
    </div>
  )
  return host ? createPortal(wheelNode, host) : wheelNode
}
