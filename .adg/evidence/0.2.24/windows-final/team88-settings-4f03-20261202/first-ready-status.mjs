import assert from 'node:assert/strict'
import { open } from 'node:fs/promises'
import { join, resolve, win32 } from 'node:path'
import { pathToFileURL } from 'node:url'
import { setTimeout as delay } from 'node:timers/promises'

// Runs in the WebView. Observe real callbacks without replacing any bridge method.
function install() {
  const bridge = window.__TAURI_INTERNALS__
  if (window.__team88FirstStatus) throw Error('A first Status observer is already attached')
  const methods = [bridge.invoke, bridge.ipc, bridge.runCallback]
  const rows = [], ids = new Map()
  const tracked = new Set(['app_about', 'runtime_preparation_status', 'runtime_source', 'discover_environment', 'get_status_snapshot'])
  function input(event) { rows.push({ cmd: 'user-input', type: event.type, at: performance.now() }) }
  document.addEventListener('click', input, true)
  document.addEventListener('keydown', input, true)
  window.__team88FirstStatus = {
    send(msg) {
      if (!tracked.has(msg?.cmd)) return
      const row = { cmd: msg.cmd, id: msg.callback, at: performance.now() }
      rows.push(row)
      const pair = [msg.callback, msg.error]
      for (const id of pair) ids.set(id, { row, pair })
    },
    receive(id, value) {
      const match = ids.get(id)
      if (!match) return
      const { row, pair } = match
      for (const key of pair) ids.delete(key)
      Object.assign(row, { end: performance.now(), ok: id === row.id })
      if (!row.ok) row.error = { code: value?.code, message: String(value?.message ?? value).slice(0, 450) }
      else if (row.cmd === 'runtime_preparation_status') Object.assign(row, { phase: value?.phase, attemptId: value?.attemptId })
      else if (row.cmd === 'runtime_source') row.source = value?.kind
      else if (row.cmd === 'discover_environment') row.gate = value?.gate
      else if (row.cmd === 'get_status_snapshot') Object.assign(row, { runtime: value?.matrix?.runtime,
        source: value?.source, canStart: value?.can_start, failure: value?.status_failure ?? null })
    },
    sample() {
      const scope = document.querySelector('[data-testid="overview-motion"]')
      const actions = [...(scope?.querySelectorAll('.motion-actions button') ?? [])].filter(b => b.getClientRects().length)
      return { rows, frameAt: performance.now(), title: scope?.querySelector('.motion-mainline span')?.textContent.trim(),
        buttons: actions.map(b => ({ text: b.textContent.trim(), enabled: !b.disabled && b.getAttribute('aria-disabled') !== 'true' })),
        intact: methods[0] === bridge.invoke && methods[1] === bridge.ipc && methods[2] === bridge.runCallback }
    },
    dispose() {
      document.removeEventListener('click', input, true)
      document.removeEventListener('keydown', input, true)
      delete window.__team88FirstStatus
    },
  }
  return true
}

// Both the backend response and a positive UI observation must fit the same clock budget.
export function firstReadySample(view) {
  assert(view.intact, 'Tauri bridge changed')
  const { rows, frameAt, title, buttons } = view
  assert(!rows.some(r => r.cmd === 'user-input'), 'User input occurred during the automatic observation')
  const supplied = rows.find(r => r.cmd === 'runtime_preparation_status' && r.ok && r.phase === 'supplied')
  if (!supplied) return null
  assert(supplied.attemptId && rows.some(r => r.cmd === supplied.cmd && r.ok && r.end <= supplied.end &&
    r.attemptId === supplied.attemptId && ['checking','preparing','verifying','extracting','assembling','activating'].includes(r.phase)),
    'Missed local preparation before the supplied attempt')
  const source = rows.find(r => r.cmd === 'runtime_source' && r.at >= supplied.end && r.ok && r.source === 'managed')
  const ready = source && rows.find(r => r.cmd === 'discover_environment' && r.at >= source.end && r.ok && r.gate === 'ready')
  if (!ready) return null
  const queries = rows.filter(r => r.cmd === 'get_status_snapshot' && r.at >= ready.end)
  const first = queries[0]
  const firstNonBusy = queries.find(r => !(r.ok === false && r.error?.code === 14 && r.error.message.includes('status_sample_in_progress')))
  const reply = firstNonBusy?.end != null ? firstNonBusy : null
  if (reply) assert(reply.ok && reply.source === 'live' && reply.canStart === true && reply.runtime === 'stopped' && !reply.failure,
    'First automatic Status did not prove idle: ' + JSON.stringify(reply))
  assert(frameAt - ready.end <= 5000, 'No confirmed idle response and enabled Start within five seconds of readiness')
  if (!reply || title !== '未运行' || !buttons.some(b => b.text === '启动 OpenCodex' && b.enabled)) return null
  return { attemptId: supplied.attemptId, readyAt: ready.end, firstStatusAt: first.at, replyAt: reply.end,
    statusMs: reply.end - first.at, readyToVisibleMs: frameAt - ready.end, requestId: reply.id }
}

async function run() {
  const [endpoint, checkout, root, reportPath] = process.argv.slice(2)
  assert(endpoint && checkout && win32.isAbsolute(root) && reportPath, 'Usage: node first-ready-status.mjs <loopback endpoint> <source checkout> <expected aggregate root> <new report>')
  const { connect } = await import(pathToFileURL(join(resolve(checkout), 'test/smoke/post021-windows-final/cdp-session.mjs')))
  const canonical = p => win32.toNamespacedPath(win32.resolve(p)).toLowerCase()
  const relativeReport = win32.relative(canonical(root), canonical(reportPath))
  assert(win32.isAbsolute(relativeReport) || relativeReport.startsWith('..' + win32.sep), 'The report belongs outside the tested root')
  const output = await open(reportPath, 'wx')
  const report = { expectedRoot: root, startedUtc: new Date().toISOString(), firstError: null }
  const breaks = []
  let session, installed = false
  try {
    session = await connect(endpoint)
    const { evaluate, invoke, call } = session
    await call('Debugger.enable')
    const limit = performance.now() + 10000
    while (!await evaluate('typeof window.__TAURI_INTERNALS__?.ipc === "function"')) {
      assert(performance.now() < limit, 'Real WebView bridge was not ready')
      await delay(25)
    }
    installed = await evaluate('(' + install.toString() + ')()')
    for (const [method, capture] of [['ipc','send(message)'],['runCallback','receive(id,data)']]) {
      const handle = await call('Runtime.evaluate', { expression: 'window.__TAURI_INTERNALS__.' + method, objectGroup: 'team88-status' })
      assert(handle.result?.objectId && handle.result.type === 'function', 'Missing bridge function ' + method)
      const point = await call('Debugger.setBreakpointOnFunctionCall', { objectId: handle.result.objectId,
        condition: '(window.__team88FirstStatus.' + capture + ',false)' })
      breaks.push(point.breakpointId)
    }
    const about = await invoke('app_about')
    assert.equal(about.version, '0.2.24')
    const config = await invoke('get_data_root_config')
    report.root = config.aggregateRoot
    report.home = config.currentOpencodexHome
    assert.equal(canonical(report.root), canonical(root))
    assert.equal(canonical(report.home), canonical(join(root, 'opencodex', 'home')))
    const deadline = performance.now() + 300000
    while (performance.now() < deadline) {
      report.view = await evaluate('window.__team88FirstStatus.sample()')
      assert(report.view.rows.some(r => r.cmd === 'app_about' && r.ok), 'Observer missed the real app_about reply')
      report.observation = firstReadySample(report.view)
      if (report.observation) break
      const lastPrep = report.view.rows.filter(r => r.cmd === 'runtime_preparation_status' && r.ok).at(-1)
      assert(!['failed','removed','review'].includes(lastPrep?.phase), 'Local preparation ended in ' + lastPrep?.phase)
      await delay(lastPrep?.phase === 'supplied' ? 25 : 120)
    }
    assert(report.observation, 'Ready and its automatic Status were not both observed')
  } catch (error) { report.firstError = error.message; process.exitCode = 1 }
  finally {
    try {
      if (session) {
        for (const breakpointId of breaks) await session.call('Debugger.removeBreakpoint', { breakpointId })
        if (installed) await session.evaluate('window.__team88FirstStatus.dispose()')
        await session.call('Runtime.releaseObjectGroup', { objectGroup: 'team88-status' })
      }
    } catch (error) { report.cleanupError = error.message; process.exitCode = 1 }
    session?.close()
    report.finishedUtc = new Date().toISOString()
    try { await output.writeFile(JSON.stringify(report, null, 2) + '\n') } finally { await output.close() }
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) await run()
