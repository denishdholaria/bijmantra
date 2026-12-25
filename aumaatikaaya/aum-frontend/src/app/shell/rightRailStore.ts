import { create } from 'zustand'

// The shell owns Agents. REEVU and notifications retain their existing stores.
interface RightRailState {
  agentsOpen: boolean
  setAgentsOpen: (open: boolean) => void
  toggleAgents: () => void
}

export const useRightRailStore = create<RightRailState>((set) => ({
  agentsOpen: false,
  setAgentsOpen: (agentsOpen) => set({ agentsOpen }),
  toggleAgents: () => set((state) => ({ agentsOpen: !state.agentsOpen })),
}))
