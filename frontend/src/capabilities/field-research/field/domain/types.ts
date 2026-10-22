/**
 * Field domain — canonical types.
 */
export interface Field { fieldDbId: string; fieldName: string; locationDbId?: string; }
export interface Plot { plotDbId: string; fieldDbId: string; germplasmDbId?: string; }
