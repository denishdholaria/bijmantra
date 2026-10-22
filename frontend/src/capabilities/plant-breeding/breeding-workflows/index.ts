/**
 * Breeding capability — public boundary (§10)
 * Cross-capability imports must go through this file.
 */

export { breedingManifest } from './manifest';
export type { Program, Trial, Study, StudyRecord, StudyCreateInput, Location, Cross } from './domain/types';

/**
 * Public Study read/write contract.
 *
 * External consumers must import Study data operations from this boundary,
 * never from `breeding-workflows/data/*` internals and never from the legacy
 * `apiClient` service registry. Backed by `ApiClientCore` via the
 * platform-owned authenticated transport, speaking the trial/study cell
 * contract (`/api/v2/trials/studies`). The cell registry is append-only:
 * create and read exist; update/delete/lifecycle do not.
 */
export { studyService, StudyService } from './data/studyService';
