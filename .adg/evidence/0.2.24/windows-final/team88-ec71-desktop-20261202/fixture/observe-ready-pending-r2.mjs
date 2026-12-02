import assert from 'node:assert/strict'
import { closeSync, mkdirSync, openSync, writeFileSync, existsSync } from 'node:fs'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import { discoverMainTarget } from './windows-cdp.mjs'
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const [endpoint, sandbox, reportPath] = process.argv.slice(2)
const traceName = '__ocxTeam88Combined'
const report = { accepted: false, sandbox, source: 'ec71fa48074b62bc91f2407a92eebe7bb9fbfd20', startedUtc: new Date().toISOString(), firstError: null }
let lastKnownFrame = null
let firstUnknownFrame = null
const pending = new Map()
const breakpoints = []
let socket
let nextId = 0
let installed = false

function call(method, params = {}, timeoutMs = 1500) {
  const id = ++nextId
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id)
      reject(Error(method + ' timed out'))
    }, timeoutMs)
    pending.set(id, message => {
      clearTimeout(timer)
      if (message.error) reject(Error(method + ': ' + message.error.message))
      else resolve(message.result)
    })
    socket.send(JSON.stringify({ id, method, params }))
  })
}

async function evaluate(expression, awaitPromise = false) {
  const result = await call('Runtime.evaluate', { expression, awaitPromise, returnByValue: true }, awaitPromise ? 12000 : 1500)
  assert(!result.exceptionDetails, result.exceptionDetails?.text)
  return result.result.value
}

function installTrace(key) {
  if (globalThis[key]) throw Error('Trace already installed')
  const bridge = window.__TAURI_INTERNALS__
  const tracked = ['app_about', 'runtime_preparation_status', 'discover_environment', 'get_status_snapshot', 'run_doctor']
  const ids = new Map()
  globalThis[key] = {
    sent: [], replies: [], invoke: bridge.invoke, ipc: bridge.ipc, runCallback: bridge.runCallback,
    send(input) {
      if (!tracked.includes(input?.cmd) || ids.has(input.callback)) return
      const row = { command: input.cmd, id: input.callback, at: performance.now(), origin: this.probe ?? 'ui' }
      this.sent.push(row)
      ids.set(input.callback, { row, ok: true })
      ids.set(input.error, { row, ok: false })
      row.errorId = input.error
    },
    receive(id, data) {
      const found = ids.get(id)
      if (!found) return
      const { row, ok } = found
      ids.delete(row.id)
      ids.delete(row.errorId)
      const at = performance.now()
      this.replies.push({ command: row.command, id: row.id, origin: row.origin, at, elapsedMs: at - row.at, ok,
        runtime: data?.matrix?.runtime ?? null, failure: data?.status_failure ?? null,
        canStart: data?.can_start ?? null, code: data?.code ?? null,
        message: ok ? null : String(data?.message ?? '').slice(0, 500),
        phase: data?.phase ?? null, attemptId: data?.attemptId ?? null, gate: data?.gate ?? null })
    },
  }
  return true
}

function sample(key) {
  const trace = globalThis[key]
  const bridge = window.__TAURI_INTERNALS__
  const buttons = [...document.querySelectorAll('button')].filter(button => button.getClientRects().length)
  const labels = buttons.map(button => button.textContent.trim())
  const body = document.body?.innerText ?? ''
  return {
    unchanged: trace.invoke === bridge.invoke && trace.ipc === bridge.ipc && trace.runCallback === bridge.runCallback,
    sent: trace.sent, replies: trace.replies, at: performance.now(),
    unknown: body.includes('运行状态未知'), loading: body.includes('等待首次观测'),
    preparing: body.includes('正在处理本地运行资源'),
    retry: labels.includes('重试状态'), diagnostics: labels.includes('查看诊断'),
    start: buttons.filter(button => /^启动(?: OpenCodex)?$/.test(button.textContent.trim())).map(button => ({
      disabled: button.disabled || button.getAttribute('aria-disabled') === 'true',
    })),
  }
}

async function waitForSample(predicate, timeoutMs) {
  const deadline = performance.now() + timeoutMs
  while (performance.now() < deadline) {
    const row = await evaluate('(' + sample.toString() + ')(' + JSON.stringify(traceName) + ')')
    report.lastView = row
    if (row.unknown && row.retry && row.diagnostics && !row.loading && !row.preparing) {
      firstUnknownFrame ??= { at: row.at, previousAt: lastKnownFrame }
    } else {
      lastKnownFrame = row.at
      firstUnknownFrame = null
    }
    assert(row.unchanged, 'Tauri bridge changed during tracing')
    if (predicate(row)) return row
    await delay(25)
  }
  throw Error('Observation deadline expired')
}

try {
  const target = await discoverMainTarget(endpoint, { pollIntervalMs: 50 })
  const ws = new URL(target.webSocketDebuggerUrl)
  assert.equal(ws.protocol, 'ws:')
  assert(['127.0.0.1', 'localhost'].includes(ws.hostname))
  assert.equal(ws.port, new URL(endpoint).port)
  socket = new WebSocket(ws)
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(Error('CDP open timed out')), 5000)
    socket.addEventListener('open', () => { clearTimeout(timer); resolve() }, { once: true })
    socket.addEventListener('error', () => { clearTimeout(timer); reject(Error('CDP connection failed')) }, { once: true })
  })
  socket.addEventListener('message', ({ data }) => {
    const message = JSON.parse(data)
    const complete = pending.get(message.id)
    pending.delete(message.id)
    complete?.(message)
  })
  const key = JSON.stringify(traceName)
  const current = join(sandbox, 'program', 'runtime', 'current.json')
  const failures = report.failures = []
  async function record(stage, work) {
    try { await work() } catch (error) {
      failures.push({ stage, error: error.message })
      report.firstError ??= stage + ': ' + error.message
      process.exitCode = 1
    }
  }
  await record('traceSetup', async () => {
    const deadline = performance.now() + 5000
    while (!(await evaluate("typeof window.__TAURI_INTERNALS__?.ipc === 'function'"))) {
      assert(performance.now() < deadline, 'The Tauri bridge did not initialize')
      await delay(50)
    }
    await call('Debugger.enable')
    assert(await evaluate('(' + installTrace.toString() + ')(' + key + ')'))
    installed = true
    for (const [name, expression] of [['ipc', 'send(message)'], ['runCallback', 'receive(id,data)']]) {
      const { result, exceptionDetails } = await call('Runtime.evaluate', {
        expression: 'window.__TAURI_INTERNALS__.' + name, objectGroup: traceName,
      })
      assert(!exceptionDetails && result?.type === 'function' && result.objectId, 'Missing real bridge function ' + name)
      const resultOfBreakpoint = await call('Debugger.setBreakpointOnFunctionCall', {
        objectId: result.objectId, condition: '(globalThis[' + key + '].' + expression + ',false)',
      })
      breakpoints.push(resultOfBreakpoint.breakpointId)
    }
    report.attached = await waitForSample(() => true, 2000)
    const about = await evaluate("window.__TAURI_INTERNALS__.invoke('app_about').then(()=>true)", true)
    assert.equal(about, true)
    await waitForSample(row => row.replies.some(reply => reply.command === 'app_about' && reply.ok), 2000)
    report.sentinelVerified = true
  })
  assert(report.sentinelVerified, 'Observer did not attach before Status')
  assert(existsSync(current), 'Verified local runtime selection is missing')
  async function observeStatus(label, since, fresh) {
    const observed = await waitForSample(row => {
      const requests = row.sent.filter(x => x.command === 'get_status_snapshot' && x.at >= since)
      const ids = new Set(requests.map(request => request.id))
      const replies = row.replies.filter(reply => ids.has(reply.id))
      const uiMs = row.at - since
      report[label] = { since, requests, replies, frameAt: row.at, start: row.start, unknown: row.unknown, uiMs }
      assert(uiMs <= 5000, label + ': no verified result and GUI state within five seconds of refresh')
      for (const response of replies) {
        if (!response.ok) {
          assert(response.code === 14 && response.message.includes('status_sample_in_progress'), label + ': ' + response.message)
        }
      }
      const reply = replies.find(response => response.ok)
      if (!reply) return false
      assert.equal(reply.canStart, fresh, label + ': unexpected can_start; ' + JSON.stringify(reply))
      if (fresh) assert(reply.runtime === 'stopped' && !reply.failure, label + ': no verified idle snapshot')
      const reached = fresh ? row.start.some(x => !x.disabled) && !row.unknown : row.unknown && row.start.every(x => x.disabled)
      return reached
    }, 10000)
    assert(report[label].uiMs <= 5000, label + ': UI exceeded five seconds')
    return observed
  }
  const readySince = await evaluate("(()=>{const b=document.querySelector('button.topbar-refresh');if(!b||b.disabled)throw Error('Refresh unavailable');const t=performance.now();b.click();return t})()")
  await observeStatus('readyRefresh', readySince, true)
  report.fixture = execFileSync(fileURLToPath(new URL('./team88-stage-pending.exe', import.meta.url)), [sandbox], { encoding: 'utf8', timeout: 6000 }).trim()
  const since = await evaluate("(()=>{const b=document.querySelector('button.topbar-refresh');if(!b||b.disabled)throw Error('Refresh unavailable');const t=performance.now();b.click();return t})()")
  await observeStatus('pending', since, false)
} catch (error) {
  report.firstError = error.message
  process.exitCode = 1
} finally {
  for (const breakpointId of breakpoints) {
    await call('Debugger.removeBreakpoint', { breakpointId }).catch(() => {})
  }
  if (installed) {
    await evaluate('delete globalThis[' + JSON.stringify(traceName) + ']').catch(() => {})
    await call('Runtime.releaseObjectGroup', { objectGroup: traceName }).catch(() => {})
  }
  socket?.close()
  report.finishedUtc = new Date().toISOString()
  const fd = openSync(reportPath, 'wx')
  try { writeFileSync(fd, JSON.stringify(report, null, 2) + '\n') } finally { closeSync(fd) }
}
