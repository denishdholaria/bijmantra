/**
 * Crossing Planner Page - Thin Adapter
 * Delegates to divisions/breeding/cross-planning/CrossPlanningWorkspace
 */
import { CrossPlanningWorkspace } from '@/capabilities/plant-breeding/breeding-workflows/cross-planning';

export function CrossingPlanner() {
  return <CrossPlanningWorkspace />;
}
