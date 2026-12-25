/**
 * Reevu Conversation Branching
 *
 * Lightweight branching for REEVU chat sessions, enabling scientific
 * exploration of alternative approaches without losing context.
 *
 * Design principles:
 * - Minimal state: branch metadata + parent reference
 * - No new dependencies beyond existing React/Zustand
 * - Follows existing ReevuMessage patterns
 * - Persisted to localStorage alongside conversation history
 */

import { useState, useCallback, useRef } from 'react'
import type { ReevuMessage } from './useReevuChat'

// ============================================
// TYPES
// ============================================

export interface ReevuBranch {
  id: string
  name: string
  parentBranchId: string | null
  createdAt: Date
  messageCount: number
  isCurrent: boolean
}

export interface ReevuBranchState {
  branches: ReevuBranch[]
  currentBranchId: string
  messagesByBranch: Record<string, ReevuMessage[]>
}

export interface UseReevuBranchesReturn {
  branches: ReevuBranch[]
  currentBranchId: string
  currentBranch: ReevuBranch | undefined
  messages: ReevuMessage[]
  createBranch: (name: string) => string
  switchBranch: (branchId: string) => void
  deleteBranch: (branchId: string) => boolean
  renameBranch: (branchId: string, name: string) => void
  addMessage: (message: ReevuMessage) => void
  clearBranch: (branchId: string) => void
  getBranchMessages: (branchId: string) => ReevuMessage[]
}

// ============================================
// CONSTANTS
// ============================================

const STORAGE_KEY = 'reevu_conversation_branches'
const MAX_BRANCHES = 10

// ============================================
// HOOK
// ============================================

export function useReevuBranches(initialMessages: ReevuMessage[] = []): UseReevuBranchesReturn {
  const [state, setState] = useState<ReevuBranchState>(() => {
    // Try to load from localStorage
    try {
      const stored = localStorage.getItem(STORAGE_KEY)
      if (stored) {
        const parsed = JSON.parse(stored)
        return {
          branches: parsed.branches || [createMainBranch()],
          currentBranchId: parsed.currentBranchId || 'main',
          messagesByBranch: parsed.messagesByBranch || { main: initialMessages },
        }
      }
    } catch {
      // Fall through to default
    }
    return {
      branches: [createMainBranch()],
      currentBranchId: 'main',
      messagesByBranch: { main: initialMessages },
    }
  })

  // Persist to localStorage on changes
  const persistState = useCallback((newState: ReevuBranchState) => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({
        branches: newState.branches,
        currentBranchId: newState.currentBranchId,
        messagesByBranch: newState.messagesByBranch,
      }))
    } catch {
      // Ignore storage errors
    }
  }, [])

  const createMainBranch = (): ReevuBranch => ({
    id: 'main',
    name: 'Main',
    parentBranchId: null,
    createdAt: new Date(),
    messageCount: 0,
    isCurrent: true,
  })

  const createBranch = useCallback((name: string): string => {
    const branchId = `branch-${Date.now()}`
    setState((prev) => {
      if (prev.branches.length >= MAX_BRANCHES) {
        return prev // Don't create more than MAX_BRANCHES
      }

      const newBranch: ReevuBranch = {
        id: branchId,
        name,
        parentBranchId: prev.currentBranchId,
        createdAt: new Date(),
        messageCount: 0,
        isCurrent: false,
      }

      // Copy messages from parent branch
      const parentMessages = prev.messagesByBranch[prev.currentBranchId] || []
      const newMessages = [...parentMessages]

      const newState: ReevuBranchState = {
        branches: [...prev.branches, newBranch],
        currentBranchId: branchId,
        messagesByBranch: {
          ...prev.messagesByBranch,
          [branchId]: newMessages,
        },
      }
      persistState(newState)
      return newState
    })
    return branchId
  }, [persistState])

  const switchBranch = useCallback((branchId: string) => {
    setState((prev) => {
      if (!prev.branches.some((b) => b.id === branchId)) {
        return prev
      }
      const newState: ReevuBranchState = {
        ...prev,
        currentBranchId: branchId,
        branches: prev.branches.map((b) => ({
          ...b,
          isCurrent: b.id === branchId,
        })),
      }
      persistState(newState)
      return newState
    })
  }, [persistState])

  const deleteBranch = useCallback((branchId: string): boolean => {
    if (branchId === 'main') return false // Can't delete main
    let deleted = false
    setState((prev) => {
      const branchExists = prev.branches.some((b) => b.id === branchId)
      if (!branchExists) return prev

      const { [branchId]: _, ...remainingMessages } = prev.messagesByBranch
      const newState: ReevuBranchState = {
        branches: prev.branches.filter((b) => b.id !== branchId),
        currentBranchId: prev.currentBranchId === branchId ? 'main' : prev.currentBranchId,
        messagesByBranch: remainingMessages,
      }
      persistState(newState)
      deleted = true
      return newState
    })
    return deleted
  }, [persistState])

  const renameBranch = useCallback((branchId: string, name: string) => {
    setState((prev) => {
      const newState: ReevuBranchState = {
        ...prev,
        branches: prev.branches.map((b) =>
          b.id === branchId ? { ...b, name } : b
        ),
      }
      persistState(newState)
      return newState
    })
  }, [persistState])

  const addMessage = useCallback((message: ReevuMessage) => {
    setState((prev) => {
      const currentMessages = prev.messagesByBranch[prev.currentBranchId] || []
      const newMessages = [...currentMessages, message]
      const newState: ReevuBranchState = {
        ...prev,
        messagesByBranch: {
          ...prev.messagesByBranch,
          [prev.currentBranchId]: newMessages,
        },
        branches: prev.branches.map((b) =>
          b.id === prev.currentBranchId
            ? { ...b, messageCount: newMessages.length }
            : b
        ),
      }
      persistState(newState)
      return newState
    })
  }, [persistState])

  const clearBranch = useCallback((branchId: string) => {
    setState((prev) => {
      const newState: ReevuBranchState = {
        ...prev,
        messagesByBranch: {
          ...prev.messagesByBranch,
          [branchId]: [],
        },
        branches: prev.branches.map((b) =>
          b.id === branchId ? { ...b, messageCount: 0 } : b
        ),
      }
      persistState(newState)
      return newState
    })
  }, [persistState])

  const currentBranch = state.branches.find((b) => b.id === state.currentBranchId)
  const messages = state.messagesByBranch[state.currentBranchId] || []

  return {
    branches: state.branches,
    currentBranchId: state.currentBranchId,
    currentBranch,
    messages,
    createBranch,
    switchBranch,
    deleteBranch,
    renameBranch,
    addMessage,
    clearBranch,
    getBranchMessages: (branchId: string) => state.messagesByBranch[branchId] || [],
  }
}

export default useReevuBranches