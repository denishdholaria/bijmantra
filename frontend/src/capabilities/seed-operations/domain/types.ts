/**
 * Seed Operations domain — seed lots, processing, dispatch invariants.
 * Ownership: capabilities/seed-operations/domain
 */

export interface SeedLot {
  seedLotDbId: string;
  germplasmDbId: string;
  germplasmName: string;
  lotName: string;
  quantity: number;
  unit: string;
  location: string;
  status: 'pending' | 'approved' | 'rejected' | 'dispatched';
}

export interface ProcessingBatch {
  batchId: string;
  seedLotDbId: string;
  stage: string;
  quantity: number;
  status: string;
}

export interface Dispatch {
  dispatchId: string;
  seedLotDbId: string;
  quantity: number;
  destination: string;
  status: string;
}

export interface Warehouse {
  warehouseId: string;
  name: string;
  location: string;
  capacity: number;
}
