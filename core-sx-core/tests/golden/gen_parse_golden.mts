import { parseProject } from './spdParser.ts'
const p = parseProject(process.argv[2])
// strip machine-specific absolute paths into relative for golden compare
const root = p.rootPath
const rel = (s?: string) => s ? s.replace(root, '<ROOT>') : s
const out = {
  rootPath: '<ROOT>', warnings: p.warnings, tags: p.tags,
  waves: p.waves.map(w => ({...w, dataPath: rel(w.dataPath), sourcePrmPath: rel(w.sourcePrmPath)})),
  kits: p.kits.map(k => ({...k, sourcePath: rel(k.sourcePath), rawText: k.rawText.length, pads: k.pads.map(x => ({...x, waveDataPath: rel(x.waveDataPath)}))}))
}
console.log(JSON.stringify(out))
