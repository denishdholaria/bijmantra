// Shim for dexie-react-hooks to avoid typecheck failures from upstream .ts sources.
// See: node_modules/dexie-react-hooks/dist re-exports ../src/*.ts
export function useLiveQuery<T = any>(
  querier: () => T | Promise<T>,
  deps?: any[],
): T | undefined;
export const useObservable: any;
export const usePermissions: any;
export const useDocument: any;
export const useSuspendingLiveQuery: any;
export const useSuspendingObservable: any;