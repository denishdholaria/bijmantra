import type { ApiClientCore } from '@/lib/api/core/client'
import type { BrAPIListResponse, BrAPIResponse } from '@/lib/api/core/types'
import { platformTransport } from '@/platform/auth/transport'
import type { StudyCreateInput, StudyRecord } from '../domain/types'

type BrAPIStudy = {
  studyDbId: string
  studyName: string
  code: string | null
  trialDbId: string | null
  locationDbId: string | null
  seasonDbId: string | null
  studyType: string | null
  studyDescription: string | null
  layoutRefs: string[]
}

interface SavedStudy {
  id: string
  name: string
  code: string | null
  trial_id: string | null
  location_id: string | null
  season_id: string | null
  study_type: string | null
  description: string | null
  layout_refs: string[]
}

function toRecord(study: BrAPIStudy): StudyRecord {
  return {
    ...study,
    code: study.code ?? '',
    trialDbId: study.trialDbId ?? '',
    locationDbId: study.locationDbId ?? '',
    seasonDbId: study.seasonDbId ?? '',
    studyType: study.studyType ?? undefined,
    studyDescription: study.studyDescription ?? undefined,
    replayed: false,
  }
}

export class StudyService {
  constructor(private client: ApiClientCore) {}

  async getStudies(page = 0, pageSize = 100): Promise<BrAPIListResponse<StudyRecord>> {
    const response = await this.client.get<BrAPIListResponse<BrAPIStudy>>(`/brapi/v2/studies?page=${page}&pageSize=${pageSize}`)
    return { ...response, result: { data: response.result.data.map(toRecord) } }
  }

  async getStudy(id: string): Promise<StudyRecord> {
    const response = await this.client.get<BrAPIResponse<BrAPIStudy>>(`/brapi/v2/studies/${encodeURIComponent(id)}`)
    return toRecord(response.result)
  }

  async getLocation(id: string, signal: AbortSignal) {
    const { result } = await this.client.get<BrAPIResponse<{ locationName: string }>>(
      `/brapi/v2/locations/${encodeURIComponent(id)}`, { signal },
    )
    return result
  }

  async getSeason(id: string, signal: AbortSignal) {
    const { result } = await this.client.get<BrAPIResponse<{ seasonName: string; year: number | null }>>(
      `/brapi/v2/seasons/${encodeURIComponent(id)}`, { signal },
    )
    return result
  }

  async createStudy(input: StudyCreateInput): Promise<StudyRecord> {
    const saved = await this.client.post<SavedStudy>('/api/v2/core/studies', {
      code: input.code,
      name: input.studyName,
      trial_id: input.trialDbId,
      location_id: input.locationDbId || undefined,
      season_id: input.seasonDbId || undefined,
      study_type: input.studyType,
      description: input.studyDescription,
      layout_refs: input.layoutRefs ?? [],
    })
    return toRecord({
      studyDbId: saved.id, studyName: saved.name, code: saved.code, trialDbId: saved.trial_id,
      locationDbId: saved.location_id, seasonDbId: saved.season_id, studyType: saved.study_type,
      studyDescription: saved.description, layoutRefs: saved.layout_refs,
    })
  }

  async listReferences<T>(resource: 'trials' | 'locations' | 'seasons', signal: AbortSignal): Promise<T[]> {
    const records: T[] = []
    let pages = 1
    for (let page = 0; page < pages; page++) {
      const response = await this.client.get<BrAPIListResponse<T>>(
        `/brapi/v2/${resource}?page=${page}&pageSize=1000`, { signal },
      )
      pages = response.metadata.pagination.totalPages
      records.push(...response.result.data)
    }
    return records
  }
}

export const studyService = new StudyService(platformTransport)
