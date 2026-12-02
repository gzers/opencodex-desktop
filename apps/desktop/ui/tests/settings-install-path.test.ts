import { installNativeDialogStub } from './helpers/nativeDialog'
import { createPinia, setActivePinia } from 'pinia'
import { DOMWrapper, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import SettingsRoute from '@/features/runtime/components/RuntimeInstallDialog.vue'
import { useRuntimeStore } from '@/features/runtime/store'
import { useAboutStore } from '@/features/about/store'
import { useDataRootStore } from '@/features/data-root/store'
import { useRouteStore } from '@/stores/routes'

const invoke = vi.fn()
const selectDirectory = vi.hoisted(() => vi.fn(async (): Promise<string | null> => null))
vi.mock('@tauri-apps/api/core', () => ({ invoke: (...args: unknown[]) => invoke(...args) }))
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => {} }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: selectDirectory }))
const pages: Array<ReturnType<typeof mount>> = []
beforeEach(() => {
  installNativeDialogStub(); invoke.mockReset(); selectDirectory.mockReset(); selectDirectory.mockResolvedValue(null) })
afterEach(() => pages.splice(0).forEach(page => page.unmount()))

async function setup(platform: string, root: string, prefix: string) {
  const pinia = createPinia()
  setActivePinia(pinia)
  useAboutStore().app = { name: 'OpenCodeX Desktop', version: '0.1.10', platform,
    identifier: 'com.gzers.opencodex.desktop', framework: 'Tauri v2', license: 'MIT License' }
  const runtime = useRuntimeStore()
  runtime.source = { kind: 'managed', path: null, version: null, resolvedAt: null,
    managedEntry: null, managedPrefix: prefix, defaultPrefix: prefix,
    explicitPath: null, insideDataRoot: true, history: [] }
  useDataRootStore().config = { currentDataRoot: root, activeDataRoot: root,
    opencodexHome: root, currentOpencodexHome: root, opencodexHomeMode: 'inside', runtimeActive: true }
  invoke.mockImplementation(async command => {
    if (command === 'runtime_protection_status') return { state: 'none', version: null, backupId: null }
    if (command === 'runtime_source') return runtime.source
    if (command === 'get_data_root_config') return useDataRootStore().config
    return null
  })
  useRouteStore().go('settings', { section: 'installation' })
  const page = mount(SettingsRoute, { global: { plugins: [pinia] } })
  pages.push(page)
  await flushPromises()
  runtime.requestInstallModal('registry'); await flushPromises()
  const modal = new DOMWrapper(document.body).get('[data-testid="runtime-install-modal"]')
  await modal.get('[data-testid="wiz-ack"]').setValue(true)
  const next = () => modal.findAll('button').find(button => button.text() === '开始安装')!
  return { modal, next }
}

describe('installation prefix platform syntax and landing hint', () => {
  it.each([
    ['\\\\?\\D:\\Software\\OpenCodeX Desktop\\data/runtime/opencodex', 'D:\\Software\\OpenCodeX Desktop\\data\\runtime\\opencodex'],
    ['\\\\?\\UNC\\server\\share\\OpenCodeX Desktop\\runtime', '\\\\server\\share\\OpenCodeX Desktop\\runtime'],
  ])('displays the same readable identity on prefill and reset: %s', async (prefix, expected) => {
    const { modal } = await setup('Windows', 'D:\\Software\\OpenCodeX Desktop\\data', prefix)
    expect((modal.get('#wiz-prefix').element as HTMLInputElement).value).toBe(expected)
    await modal.get('#wiz-prefix').setValue('relative')
    await modal.findAll('button').find(button => button.text() === '恢复默认')!.trigger('click')
    expect((modal.get('#wiz-prefix').element as HTMLInputElement).value).toBe(expected)
  })

  it('uses the original extended path when confirming a long installation prefix', async () => {
    const tail = 'long directory\\'.repeat(25) + 'runtime'
    const prefix = '\\\\?\\D:\\' + tail
    const { modal, next } = await setup('Windows', 'D:\\data', prefix)
    expect((modal.get('#wiz-prefix').element as HTMLInputElement).value).toBe('D:\\' + tail)
    await next().trigger('click'); await flushPromises()
    expect(invoke).toHaveBeenCalledWith('install_runtime', { request: expect.objectContaining({ prefix }) })
  })

  it('displays the chosen directory and submits its original identity', async () => {
    const { modal, next } = await setup('Windows', 'D:\\data', 'D:\\data\\runtime')
    const selected = '\\\\?\\D:\\My App\\Selected Folder/runtime'
    selectDirectory.mockResolvedValue(selected)
    await modal.findAll('button').find(button => button.text() === '选择…')!.trigger('click')
    await flushPromises()
    expect((modal.get('#wiz-prefix').element as HTMLInputElement).value).toBe('D:\\My App\\Selected Folder\\runtime')
    await next().trigger('click'); await flushPromises()
    expect(invoke).toHaveBeenCalledWith('install_runtime', { request: expect.objectContaining({ prefix: selected }) })
  })
  it.each([
    ['C:\\Tools\\OpenCodeX\\data', 'C:\\Tools\\OpenCodeX\\data\\runtime\\opencodex'],
    ['F:\\Apps with spaces\\OpenCodeX\\data', 'F:\\Apps with spaces\\OpenCodeX\\data\\runtime\\opencodex'],
    ['D:\\Tools\\data', 'd:/tools/DATA/runtime/opencodex'],
    ['\\\\server\\share\\OpenCodeX\\data', '\\\\SERVER\\share\\opencodex\\DATA\\runtime'],
  ])('allows a fully qualified Windows prefix %s and only then advances', async (root, prefix) => {
    const { modal, next } = await setup('Windows', root, prefix)
    expect(next().attributes('disabled')).toBeUndefined()
    expect(modal.text()).toContain('落点：数据根内')
    expect(invoke.mock.calls.map(call => call[0])).not.toContain('install_runtime')
    await next().trigger('click'); await flushPromises()
    expect(invoke.mock.calls.some(call => call[0] === 'install_runtime')).toBe(true)
  })

  it.each([
    ['D:\\Tools\\data', 'D:\\Tools\\data-sibling\\runtime'],
    ['\\\\server\\share\\data', '\\\\server\\other-share\\data\\runtime'],
    ['/Users/fixture/data', '/Users/fixture/data-other/runtime'],
  ])('does not treat a string-prefix sibling as inside %s', async (root, prefix) => {
    const { modal } = await setup(root.startsWith('/') ? 'macOS' : 'Windows', root, prefix)
    expect(modal.text()).toContain('落点：数据根外')
  })

  it.each(['C:relative', '\\runtime', 'runtime', 'C:\\', '\\\\server\\share', '\\\\server',
    '\\\\?\\GLOBALROOT\\Device\\HarddiskVolume1', 'D:\\data\\..\\Windows', 'D:\\data\\.\\runtime'])
    ('keeps ambiguous, root or non-normal Windows path %s from advancing', async prefix => {
      const { next } = await setup('Windows', 'D:\\data', prefix)
      expect(next().attributes('disabled')).toBeDefined()
      expect(invoke.mock.calls.map(call => call[0])).not.toContain('install_runtime')
    })

  it.each(['/System/opencodex', '/usr/local/opencodex', '/', 'C:\\runtime'])
    ('retains POSIX protected/absolute checks for macOS %s', async prefix => {
      const { next } = await setup('macOS', '/Users/fixture/data', prefix)
      expect(next().attributes('disabled')).toBeDefined()
    })

  it('updates the syntax check when the host platform fact arrives without changing the selected prefix', async () => {
    const prefix = 'E:\\Applications\\OpenCodeX\\data\\runtime\\opencodex'
    const { modal, next } = await setup('unknown', 'E:\\Applications\\OpenCodeX\\data', prefix)
    expect(next().attributes('disabled')).toBeDefined()
    useAboutStore().app!.platform = 'Windows'
    await flushPromises()
    expect(next().attributes('disabled')).toBeUndefined()
    expect((modal.get('#wiz-prefix').element as HTMLInputElement).value).toBe(prefix)
  })

  it.each([
    ' \\\\?\\D:\\Applications\\OpenCodeX\\data\\runtime\\opencodex',
    '\\\\?\\UNC\\server\\share\\OpenCodeX\\data\\runtime\\opencodex',
  ])('accepts a Windows extended path returned by the host for %s', async prefix => {
    const { next } = await setup('Windows', 'D:\\Applications\\OpenCodeX\\data', prefix.trim())
    expect(next().attributes('disabled')).toBeUndefined()
  })

  it('passes the confirmed Windows path unchanged and displays a native permission rejection without retrying scripts', async () => {
    const prefix = 'E:\\Protected by host policy\\opencodex'
    const { modal, next } = await setup('Windows', 'D:\\OpenCodeX\\data', prefix)
    expect(next().attributes('disabled')).toBeUndefined()
    const read = invoke.getMockImplementation()!
    invoke.mockImplementation(async (command, ...args) => {
      if (command === 'install_runtime') throw { message: '安装位置落在系统保护目录内，已拒绝' }
      return read(command, ...args)
    })
    await next().trigger('click')
    await flushPromises()
    const requests = invoke.mock.calls.filter(([command]) => command === 'install_runtime')
    expect(requests).toHaveLength(1)
    expect(requests[0]![1].request).toMatchObject({ prefix, source: 'registry', allowScripts: false })
    expect(modal.get('[data-testid="wiz-error"]').text()).toContain('系统保护目录')
    expect(modal.get('[data-testid="wiz-status"]').text()).toContain('安装失败')
    expect(modal.find('[role="progressbar"]').exists()).toBe(false)
    expect(modal.find('[data-testid="wiz-allow-scripts"]').exists()).toBe(false)
  })

  it('permits exactly the explicit scripts-required retry from the real numeric error envelope', async () => {
    const { modal, next } = await setup('Windows', 'D:\\data', 'D:\\data\\runtime\\opencodex')
    const read = invoke.getMockImplementation()!
    invoke.mockImplementation(async (command, ...args) => {
      if (command === 'install_runtime') throw { code: 14, message: 'managed runtime operation failed: scripts_required; 该包需要执行安装脚本才能生成入口；需要你的二次确认' }
      return read(command, ...args)
    })
    await next().trigger('click')
    await flushPromises()
    expect(invoke.mock.calls.filter(([name]) => name === 'install_runtime')).toHaveLength(1)
    const retry = modal.get('[data-testid="wiz-allow-scripts"]')
    expect(retry.attributes('disabled')).toBeUndefined()
    await retry.trigger('click')
    await flushPromises()
    const writes = invoke.mock.calls.filter(([name]) => name === 'install_runtime')
    expect(writes).toHaveLength(2)
    expect(writes[0]![1].request.allowScripts).toBe(false)
    expect(writes[1]![1].request.allowScripts).toBe(true)
    await modal.get('header button[aria-label="关闭"]').trigger('click')
    useRuntimeStore().requestInstallModal('registry'); await flushPromises()
    expect(useRuntimeStore().installing).toBe(false)
  })
})
