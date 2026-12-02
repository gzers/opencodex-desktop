import assert from 'node:assert/strict'
import test from 'node:test'
import { firstReadySample } from './first-ready-status.mjs'

// All times, command replies and UI states here are synthetic.
function sample() {
  return {
    intact: true, frameAt: 110, title: '未运行', buttons: [{ text: '启动 OpenCodex', enabled: true }],
    rows: [
      { cmd: 'runtime_preparation_status', at: 1, end: 2, phase: 'extracting', attemptId: 'a', ok: true },
      { cmd: 'get_status_snapshot', at: 4, end: 5, runtime: 'not_found', canStart: false, ok: true },
      { cmd: 'runtime_preparation_status', at: 9, end: 10, phase: 'supplied', attemptId: 'a', ok: true },
      { cmd: 'runtime_source', at: 12, end: 13, source: 'managed', ok: true },
      { cmd: 'discover_environment', at: 15, end: 18, gate: 'ready', ok: true },
      { cmd: 'get_status_snapshot', id: 6, at: 20, end: 98, runtime: 'stopped', source: 'live', canStart: true, ok: true },
    ],
  }
}

test('measure only the first automatic Status after readiness, including visible Start', () => {
  assert.deepEqual(firstReadySample(sample()), { attemptId: 'a', readyAt: 18, firstStatusAt: 20,
    replyAt: 98, statusMs: 78, readyToVisibleMs: 92, requestId: 6 })
})

test('require the preparation history for the same attempt', () => {
  const view = sample()
  view.rows[0].attemptId = 'other'
  assert.throws(() => firstReadySample(view), /Missed local preparation/)
  view.rows.shift()
  assert.throws(() => firstReadySample(view), /Missed local preparation/)
})

test('require both the refreshed managed source and its ready discovery', () => {
  for (const cmd of ['runtime_source', 'discover_environment']) {
    const view = sample()
    view.rows = view.rows.filter(row => row.cmd !== cmd)
    assert.equal(firstReadySample(view), null)
  }
})

test('reject a manual retry even if its backend reply looks idle', () => {
  const view = sample()
  view.rows.splice(-1, 0, { cmd: 'user-input', type: 'click', at: 19 })
  assert.throws(() => firstReadySample(view), /User input/)
})

test('a later success cannot replace an unknown, fixture or pending first reply', () => {
  for (const change of [{ runtime: 'unreachable', canStart: false }, { source: 'fixture' }, { failure: 'timeout' }]) {
    const view = sample()
    view.rows.splice(-1, 0, { ...view.rows.at(-1), ...change })
    assert.throws(() => firstReadySample(view), /First automatic Status did not prove idle/)
  }
  const pending = sample()
  pending.rows.splice(-1, 0, { cmd: 'get_status_snapshot', id: 5, at: 19 })
  assert.equal(firstReadySample(pending), null)
})

test('include automatic contention retry in the original time budget', () => {
  const view = sample()
  view.rows.splice(-1, 0, { cmd: 'get_status_snapshot', at: 18, end: 19, ok: false,
    error: { code: 14, message: 'status_sample_in_progress' } })
  assert.equal(firstReadySample(view).statusMs, 80)
  view.frameAt = 5019
  assert.throws(() => firstReadySample(view), /five seconds/)
})

test('require a visible enabled Start on the stopped overview', () => {
  for (const buttons of [[], [{ text: '启动 OpenCodex', enabled: false }], [{ text: '重试状态', enabled: true }]]) {
    const view = { ...sample(), buttons }
    assert.equal(firstReadySample(view), null)
    view.frameAt = 5100
    assert.throws(() => firstReadySample(view), /five seconds/)
  }
})

test('require intact bridge methods', () => {
  assert.throws(() => firstReadySample({ ...sample(), intact: false }), /bridge changed/)
})
