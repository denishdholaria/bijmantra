import { afterEach, describe, expect, it, vi } from 'vitest'
import { ApiClientCore } from '@/lib/api/core/client'
import { StudyService } from './studyService'

function fakeResponse(data: unknown) {
  const fetcher = vi.fn(async (_url: string, _init: RequestInit) =>
    new Response(JSON.stringify(data), { headers: { 'Content-Type': 'application/json' } }),
  )
  vi.stubGlobal('fetch', fetcher)
  return fetcher
}

describe('StudyService', () => {
  afterEach(() => vi.unstubAllGlobals())

  it('registers the study against the trial through the native endpoint', async () => {
    const fetcher = fakeResponse({
      id: 'study-1', name: 'West field', code: 'WEST-1', trial_id: 'trial-1',
      location_id: null, season_id: null, study_type: null, description: null, layout_refs: [],
    })
    const service = new StudyService(new ApiClientCore(''))
    const study = await service.createStudy({
      code: 'WEST-1', studyName: 'West field', trialDbId: 'trial-1',
      locationDbId: '', seasonDbId: '',
    })
    expect(study).toMatchObject({ studyDbId: 'study-1', trialDbId: 'trial-1' })
    const [path, init] = fetcher.mock.calls[0]
    expect(path).toBe('/api/v2/core/studies')
    expect(init.method).toBe('POST')
    expect(JSON.parse(init.body as string)).toEqual({
      code: 'WEST-1', name: 'West field', trial_id: 'trial-1', layout_refs: [],
    })
  })

  it('reads the active BrAPI study list and preserves its pagination', async () => {
    const metadata = { pagination: { currentPage: 1, pageSize: 20, totalCount: 21 } }
    const fetcher = fakeResponse({ metadata, result: { data: [{
      studyDbId: 'study-1', studyName: 'West field', code: null, trialDbId: null, layoutRefs: [],
    }] } })
    const service = new StudyService(new ApiClientCore(''))
    const result = await service.getStudies(1, 20)
    expect(fetcher.mock.calls[0][0]).toBe('/brapi/v2/studies?page=1&pageSize=20')
    expect(result.metadata).toEqual(metadata)
    expect(result.result.data[0]).toMatchObject({ studyDbId: 'study-1', code: '', trialDbId: '' })
  })
})
