/**
 * Reevu Branch Selector Component
 *
 * Minimal branch selector for REEVU chat, following existing UI patterns.
 * Uses cmdk-style dropdown with lucide icons.
 */

import { useState } from 'react'
import { GitBranch, Plus, Trash2, Edit2, Check, X } from 'lucide-react'
import { useReevuBranches } from './useReevuBranches'
import type { ReevuBranch } from './useReevuBranches'

interface BranchSelectorProps {
  branches: ReevuBranch[]
  currentBranchId: string
  onSwitch: (branchId: string) => void
  onCreate: (name: string) => void
  onDelete: (branchId: string) => boolean
  onRename: (branchId: string, name: string) => void
}

export function BranchSelector({
  branches,
  currentBranchId,
  onSwitch,
  onCreate,
  onDelete,
  onRename,
}: BranchSelectorProps) {
  const [isOpen, setIsOpen] = useState(false)
  const [newBranchName, setNewBranchName] = useState('')
  const [editingBranchId, setEditingBranchId] = useState<string | null>(null)
  const [editName, setEditName] = useState('')

  const currentBranch = branches.find((b) => b.id === currentBranchId)

  const handleCreate = () => {
    if (newBranchName.trim()) {
      onCreate(newBranchName.trim())
      setNewBranchName('')
      setIsOpen(false)
    }
  }

  const handleRename = (branchId: string) => {
    if (editName.trim()) {
      onRename(branchId, editName.trim())
      setEditingBranchId(null)
      setEditName('')
    }
  }

  return (
    <div className="relative">
      <button
        onClick={() => setIsOpen(!isOpen)}
        className="flex items-center gap-1.5 px-2 py-1 text-xs rounded-md
                   bg-shell-panel border border-shell-border hover:bg-shell-hover
                   text-shell-muted hover:text-shell transition-colors"
        title="Switch conversation branch"
      >
        <GitBranch className="w-3.5 h-3.5" />
        <span className="max-w-[120px] truncate">{currentBranch?.name || 'Main'}</span>
        <span className="text-shell-muted/60">({branches.length})</span>
      </button>

      {isOpen && (
        <div className="absolute top-full left-0 mt-1 w-64 bg-shell-panel border border-shell-border
                        rounded-lg shadow-lg z-50 overflow-hidden">
          {/* Branch list */}
          <div className="max-h-48 overflow-y-auto">
            {branches.map((branch) => (
              <div
                key={branch.id}
                className={`flex items-center gap-2 px-3 py-2 text-sm cursor-pointer
                          hover:bg-shell-hover transition-colors
                          ${branch.id === currentBranchId ? 'bg-shell-active text-shell' : 'text-shell-muted'}`}
              >
                {editingBranchId === branch.id ? (
                  <div className="flex items-center gap-1 flex-1">
                    <input
                      type="text"
                      value={editName}
                      onChange={(e) => setEditName(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') handleRename(branch.id)
                        if (e.key === 'Escape') {
                          setEditingBranchId(null)
                          setEditName('')
                        }
                      }}
                      className="flex-1 px-1 py-0.5 text-xs bg-shell border border-shell-border rounded"
                      autoFocus
                    />
                    <button onClick={() => handleRename(branch.id)} className="p-0.5 hover:text-green-500">
                      <Check className="w-3 h-3" />
                    </button>
                    <button onClick={() => { setEditingBranchId(null); setEditName('') }} className="p-0.5 hover:text-red-500">
                      <X className="w-3 h-3" />
                    </button>
                  </div>
                ) : (
                  <>
                    <button
                      onClick={() => { onSwitch(branch.id); setIsOpen(false) }}
                      className="flex-1 text-left truncate"
                    >
                      {branch.name}
                      {branch.id === 'main' && <span className="text-xs opacity-60 ml-1">(main)</span>}
                    </button>
                    <span className="text-xs opacity-60">{branch.messageCount}</span>
                    {branch.id !== 'main' && (
                      <>
                        <button
                          onClick={() => { setEditingBranchId(branch.id); setEditName(branch.name) }}
                          className="p-0.5 hover:text-shell opacity-60 hover:opacity-100"
                          title="Rename"
                        >
                          <Edit2 className="w-3 h-3" />
                        </button>
                        <button
                          onClick={() => {
                            if (onDelete(branch.id)) setIsOpen(false)
                          }}
                          className="p-0.5 hover:text-red-500 opacity-60 hover:opacity-100"
                          title="Delete"
                        >
                          <Trash2 className="w-3 h-3" />
                        </button>
                      </>
                    )}
                  </>
                )}
              </div>
            ))}
          </div>

          {/* Create new branch */}
          <div className="border-t border-shell-border p-2">
            <div className="flex items-center gap-1">
              <input
                type="text"
                value={newBranchName}
                onChange={(e) => setNewBranchName(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') handleCreate()
                  if (e.key === 'Escape') setIsOpen(false)
                }}
                placeholder="New branch name..."
                className="flex-1 px-2 py-1 text-xs bg-shell border border-shell-border rounded"
              />
              <button
                onClick={handleCreate}
                disabled={!newBranchName.trim()}
                className="p-1 rounded hover:bg-shell-hover disabled:opacity-40"
                title="Create branch"
              >
                <Plus className="w-3.5 h-3.5" />
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Click outside to close */}
      {isOpen && (
        <div
          className="fixed inset-0 z-40"
          onClick={() => setIsOpen(false)}
        />
      )}
    </div>
  )
}

export default BranchSelector