import { createHash, webcrypto } from 'node:crypto'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { platformTransport } from '@/platform/auth/transport'
import { plateManifests } from './plate-manifests'

vi.mock('@/platform/auth/transport', () => ({ platformTransport: { get: vi.fn(), post: vi.fn() } }))

beforeEach(() => { vi.stubGlobal('crypto', webcrypto) })
afterEach(() => { vi.unstubAllGlobals() })

const csv = '\uFEFFwell,sample_id\r\nA1,s1\r\n'
const source_sha256 = createHash('sha256').update(csv).digest('hex')
const manifest_sha256 = 'a'.repeat(64)
const receipt = { source_sha256, manifest_sha256, lab_handoff_id: 'order' }

it.each([
  { source_sha256: createHash('sha256').update(csv.trim()).digest('hex') },
  { manifest_sha256: 'b'.repeat(64) },
  { lab_handoff_id: 'another' },
  { lab_handoff_id: undefined },
])('rejects a mismatched receipt on save and reopen %o', async mismatch => {
  const wrong = { ...receipt, ...mismatch }
  vi.mocked(platformTransport.post).mockResolvedValueOnce(wrong)
  vi.mocked(platformTransport.get).mockResolvedValueOnce(wrong)
  await expect(plateManifests.saveReturn('p', 'm', manifest_sha256, csv, 'order')).rejects.toThrow('Could not verify')
  await expect(plateManifests.savedReturn('p', 'm', manifest_sha256, receipt, new AbortController().signal))
    .rejects.toThrow('Could not verify')
})

it('preserves BOM and line endings and rejects an unexpected order on an unbound review', async () => {
  vi.mocked(platformTransport.post).mockResolvedValueOnce(receipt).mockResolvedValueOnce(receipt)
  await expect(plateManifests.saveReturn('p', 'm', manifest_sha256, csv, 'order')).resolves.toEqual(receipt)
  await expect(plateManifests.saveReturn('p', 'm', manifest_sha256, csv)).rejects.toThrow('Could not verify')
})
