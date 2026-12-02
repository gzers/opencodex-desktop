import { createHash, randomUUID } from 'node:crypto'
import { closeSync, fstatSync, lstatSync, openSync, readFileSync, readdirSync, realpathSync, writeFileSync } from 'node:fs'
import { dirname, isAbsolute, join, relative, sep } from 'node:path'
import { isDeepStrictEqual } from 'node:util'

function lookup(path) {
  try { return lstatSync(path, { bigint: true }) } catch (error) {
    if (error.code === 'ENOENT') return null
    throw error
  }
}

function directory(path) {
  const stat = lookup(path)
  if (!stat?.isDirectory() || stat.isSymbolicLink()) throw Error('Expected a directory: ' + path)
  return [String(stat.dev), String(stat.ino)]
}

function identity(stat) {
  return [stat.dev, stat.ino, stat.size, stat.mtimeNs].map(String)
}

function record(path, lock = false) {
  const stat = lookup(path)
  if (stat === null) return null
  if (!stat.isFile() || stat.isSymbolicLink()) throw Error('Unexpected file type: ' + path)
  if (lock) return { fileId: [String(stat.dev), String(stat.ino)] }
  const fd = openSync(path, 'r')
  try {
    const opened = fstatSync(fd, { bigint: true })
    const sha256 = createHash('sha256').update(readFileSync(fd)).digest('hex')
    const info = identity(stat)
    const end = lookup(path)
    if (!end || opened.ino !== stat.ino || !isDeepStrictEqual(info, identity(end)) ||
        !isDeepStrictEqual(identity(opened), identity(fstatSync(fd, { bigint: true })))) {
      throw Error('File changed during the read: ' + path)
    }
    return { info, sha256 }
  } finally { closeSync(fd) }
}

function snapshot(root, sourceSha) {
  if (!isAbsolute(root) || !/^[a-f0-9]{40}$/.test(sourceSha)) throw Error('Expected an absolute configuration root and a full source SHA')
  const rootPath = realpathSync.native(root)
  const desktop = join(rootPath, 'desktop')
  const state = join(desktop, 'manager-state')
  const logs = join(desktop, 'logs')
  const opencodex = join(rootPath, 'opencodex')
  const homePath = join(opencodex, 'home')
  const startUtc = new Date().toISOString()
  const roots = [rootPath, desktop, state, opencodex, homePath].map(directory)
  const portSettings = join(state, 'runtime-port-settings.json')
  const files = {
    portSettings: record(portSettings), portLock: record(portSettings + '.lock', true),
    pid: record(join(homePath, 'ocx.pid')), runtimePort: record(join(homePath, 'runtime-port.json')),
    registration: record(join(homePath, 'windows024-registration.v1')),
  }
  let launchDirectories = []
  if (lookup(logs) !== null) {
    directory(logs)
    launchDirectories = readdirSync(logs).filter(name => name.startsWith('windows024-')).sort()
  }
  return { id: randomUUID(), sourceSha, rootPath, roots, startUtc, endUtc: new Date().toISOString(), files, launchDirectories }
}

function compare(before, after) {
  const fields = ['pid', 'portLock', 'portSettings', 'registration', 'runtimePort']
  for (const row of [before, after]) {
    if (!/^[a-f0-9]{40}$/.test(row.sourceSha) || !isAbsolute(row.rootPath) || row.roots?.length !== 5 ||
        !isDeepStrictEqual(Object.keys(row.files).sort(), fields) || !Array.isArray(row.launchDirectories)) {
      throw Error('Incomplete file snapshot')
    }
  }
  if (!before.id || !after.id || before.id === after.id || before.endUtc > after.startUtc || before.sourceSha !== after.sourceSha ||
      before.rootPath !== after.rootPath || !isDeepStrictEqual(before.roots, after.roots)) {
    throw Error('Expected two distinct samples of the same source and bound directories')
  }
  const changed = Object.keys(before.files).filter(key => !isDeepStrictEqual(before.files[key], after.files[key]))
  if (!isDeepStrictEqual(before.launchDirectories, after.launchDirectories)) changed.push('launchDirectories')
  return { before: before.id, after: after.id, changed, fileObservationsMatch: changed.length === 0 }
}

try {
  const [mode, ...args] = process.argv.slice(2)
  if (mode === 'take' && args.length === 3) {
    const [root, sha, destination] = args
    const result = snapshot(root, sha)
    const reportDir = relative(result.rootPath, realpathSync.native(dirname(destination)))
    if (!isAbsolute(reportDir) && reportDir !== '..' && !reportDir.startsWith('..' + sep)) {
      throw Error('Write the evidence outside the observed configuration root')
    }
    writeFileSync(destination, JSON.stringify(result, null, 2) + '\n', { flag: 'wx' })
  } else if (mode === 'compare' && args.length === 2) {
    const [before, after] = args.map(path => JSON.parse(readFileSync(path, 'utf8')))
    const result = compare(before, after)
    console.log(JSON.stringify(result))
    if (!result.fileObservationsMatch) process.exitCode = 1
  } else throw Error('Use take <root> <source-sha> <new-report> or compare <before-report> <after-report>')
} catch (error) {
  console.error(error.message)
  process.exitCode = 2
}
