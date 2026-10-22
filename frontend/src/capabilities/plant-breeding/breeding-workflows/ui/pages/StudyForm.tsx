/**
 * Study Form — register a new study.
 *
 * Product workflow recovered from the pre-convergence revision (removed in
 * 008cbdff solely because the then-current read service had no write path).
 * Reconciled to the trial/study cell contract
 * (`platform/boundary-trial/openapi/trial-v1.json`):
 * - code (curator-assigned, unique per tenant) + name are required
 * - trial/location/season are opaque UUIDv7 refs, existence-gated in-tenant
 * - studyType/description/layoutRefs are optional and bounded
 * - startDate/endDate/active are NOT in the cell contract (dates and
 *   lifecycle are deferred in the domain) and are intentionally absent
 *
 * Transport: capability-owned StudyService → ApiClientCore → Rust cell API.
 */

import { useState } from 'react'
import { useNavigate } from 'react-router-dom'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { studyService } from '@/capabilities/plant-breeding/breeding-workflows'
import {
  listTrialLocations,
  listTrialSeasons,
  listTrialTrials,
} from '@/capabilities/plant-breeding/trials/data/trialRecords'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'

interface StudyFormState {
  code: string
  studyName: string
  trialDbId: string
  locationDbId: string
  seasonDbId: string
  studyType: string
  studyDescription: string
  layoutRefs: string
}

const emptyForm: StudyFormState = {
  code: '',
  studyName: '',
  trialDbId: '',
  locationDbId: '',
  seasonDbId: '',
  studyType: '',
  studyDescription: '',
  layoutRefs: '',
}

export function StudyForm() {
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const [formData, setFormData] = useState<StudyFormState>(emptyForm)

  const { data: trialsData } = useQuery({
    queryKey: ['trials'],
    queryFn: () => listTrialTrials({ page: 1, pageSize: 100 }),
  })

  const { data: locationsData } = useQuery({
    queryKey: ['locations'],
    queryFn: () => listTrialLocations({ page: 1, pageSize: 100 }),
  })

  const { data: seasonsData } = useQuery({
    queryKey: ['seasons'],
    queryFn: () => listTrialSeasons({ page: 1, pageSize: 100 }),
  })

  const trials = trialsData?.data || []
  const locations = locationsData?.data || []
  const seasons = seasonsData?.data || []

  const layoutRefs = formData.layoutRefs
    .split(',')
    .map((ref) => ref.trim())
    .filter((ref) => ref.length > 0)
  const layoutRefsValid = layoutRefs.length <= 16 && layoutRefs.every((ref) => ref.length <= 128)

  const canSubmit =
    formData.code.trim().length > 0 &&
    formData.studyName.trim().length > 0 &&
    formData.trialDbId.trim().length > 0 &&
    formData.locationDbId.trim().length > 0 &&
    formData.seasonDbId.trim().length > 0 &&
    layoutRefsValid

  const mutation = useMutation({
    mutationFn: () =>
      studyService.createStudy({
        code: formData.code.trim(),
        studyName: formData.studyName.trim(),
        trialDbId: formData.trialDbId.trim(),
        locationDbId: formData.locationDbId.trim(),
        seasonDbId: formData.seasonDbId.trim(),
        studyType: formData.studyType.trim() || undefined,
        studyDescription: formData.studyDescription.trim() || undefined,
        layoutRefs: layoutRefs.length > 0 ? layoutRefs : undefined,
      }),
    onSuccess: (study) => {
      queryClient.invalidateQueries({ queryKey: ['studies'] })
      navigate(`/studies/${study.studyDbId}`)
    },
  })

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault()
    mutation.mutate()
  }

  const handleChange = (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => {
    const { name, value } = e.target
    setFormData((prev) => ({ ...prev, [name]: value }))
  }

  const refSelect = (
    label: string,
    value: string,
    onChange: (v: string) => void,
    options: { publicId: string; code: string; name: string }[],
    missingHint: string,
  ) => (
    <div className="space-y-2">
      <Label>{label} *</Label>
      <Select value={value} onValueChange={onChange}>
        <SelectTrigger><SelectValue placeholder={`Select ${label.toLowerCase()}`} /></SelectTrigger>
        <SelectContent>
          {options.map((option) => (
            <SelectItem key={option.publicId} value={option.publicId}>
              {option.code} — {option.name}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <Input
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder="…or paste publicId UUIDv7"
        className="font-mono text-xs"
        aria-label={`${label} UUID`}
      />
      {options.length === 0 && <p className="text-xs text-amber-600">{missingHint}</p>}
    </div>
  )

  return (
    <div className="max-w-3xl mx-auto space-y-6 animate-fade-in">
      <div className="bg-gradient-to-r from-blue-600 to-cyan-600 rounded-2xl shadow-xl p-8 text-white">
        <h1 className="text-4xl font-bold mb-2">Create New Study</h1>
        <p className="text-blue-100 text-lg">Register a study against an existing trial, location, and season</p>
      </div>

      <form onSubmit={handleSubmit} className="bg-white dark:bg-slate-800 rounded-lg shadow p-6 space-y-6">
        <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
          <div>
            <label htmlFor="code" className="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-2">
              Study Code *
            </label>
            <input
              type="text"
              id="code"
              name="code"
              value={formData.code}
              onChange={handleChange}
              className="w-full px-4 py-2 border border-gray-300 dark:border-slate-600 rounded-md focus:ring-2 focus:ring-blue-500 focus:border-transparent bg-white dark:bg-slate-700 text-gray-900 dark:text-gray-100 font-mono text-sm"
              placeholder="ST24-HYD"
            />
          </div>
          <div>
            <label htmlFor="studyName" className="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-2">
              Study Name *
            </label>
            <input
              type="text"
              id="studyName"
              name="studyName"
              value={formData.studyName}
              onChange={handleChange}
              className="w-full px-4 py-2 border border-gray-300 dark:border-slate-600 rounded-md focus:ring-2 focus:ring-blue-500 focus:border-transparent bg-white dark:bg-slate-700 text-gray-900 dark:text-gray-100"
              placeholder="Hyderabad kharif study"
            />
          </div>
        </div>

        {refSelect('Trial', formData.trialDbId, (v) => setFormData((p) => ({ ...p, trialDbId: v })), trials, 'No trials in this tenant yet — register a program and trial first.')}
        {refSelect('Location', formData.locationDbId, (v) => setFormData((p) => ({ ...p, locationDbId: v })), locations, 'No locations in this tenant yet — register one first.')}
        {refSelect('Season', formData.seasonDbId, (v) => setFormData((p) => ({ ...p, seasonDbId: v })), seasons, 'No seasons in this tenant yet — register one first.')}

        <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
          <div>
            <label htmlFor="studyType" className="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-2">
              Study Type
            </label>
            <input
              type="text"
              id="studyType"
              name="studyType"
              value={formData.studyType}
              onChange={handleChange}
              className="w-full px-4 py-2 border border-gray-300 dark:border-slate-600 rounded-md focus:ring-2 focus:ring-blue-500 focus:border-transparent bg-white dark:bg-slate-700 text-gray-900 dark:text-gray-100"
              placeholder="phenotyping"
            />
          </div>
          <div>
            <label htmlFor="layoutRefs" className="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-2">
              Layout Refs
            </label>
            <input
              type="text"
              id="layoutRefs"
              name="layoutRefs"
              value={formData.layoutRefs}
              onChange={handleChange}
              className="w-full px-4 py-2 border border-gray-300 dark:border-slate-600 rounded-md focus:ring-2 focus:ring-blue-500 focus:border-transparent bg-white dark:bg-slate-700 text-gray-900 dark:text-gray-100 font-mono text-sm"
              placeholder="LAYOUT-1, LAYOUT-2"
            />
            <p className="text-xs text-gray-500 dark:text-gray-400 mt-1">
              Comma-separated, optional. Opaque links, not data ({layoutRefs.length}/16)
              {!layoutRefsValid && <span className="text-red-600"> — over bound, will be denied 422</span>}
            </p>
          </div>
        </div>

        <div>
          <label htmlFor="studyDescription" className="block text-sm font-medium text-gray-700 dark:text-gray-300 mb-2">
            Description
          </label>
          <textarea
            id="studyDescription"
            name="studyDescription"
            value={formData.studyDescription}
            onChange={handleChange}
            rows={4}
            className="w-full px-4 py-2 border border-gray-300 dark:border-slate-600 rounded-md focus:ring-2 focus:ring-blue-500 focus:border-transparent bg-white dark:bg-slate-700 text-gray-900 dark:text-gray-100"
            placeholder="Study description"
          />
        </div>

        {!canSubmit && (
          <p className="text-xs text-gray-500 dark:text-gray-400">
            Required: code, name, trial, location, season — all refs must exist in your tenant.
          </p>
        )}

        {mutation.isError && (
          <div className="p-4 bg-red-50 dark:bg-red-900/30 border border-red-200 dark:border-red-800 rounded-md">
            <p className="text-sm text-red-600 dark:text-red-400">
              Error creating study. {mutation.error instanceof Error ? mutation.error.message : 'Please try again.'}
            </p>
          </div>
        )}

        <div className="flex gap-4">
          <button
            type="submit"
            disabled={!canSubmit || mutation.isPending}
            className="flex-1 px-6 py-3 bg-blue-600 text-white rounded-lg font-semibold hover:bg-blue-700 disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
          >
            {mutation.isPending ? 'Creating...' : 'Create Study'}
          </button>
          <button
            type="button"
            onClick={() => navigate('/studies')}
            className="px-6 py-3 border border-gray-300 dark:border-slate-600 text-gray-700 dark:text-gray-300 rounded-lg font-semibold hover:bg-gray-50 dark:hover:bg-slate-700 transition-colors"
          >
            Cancel
          </button>
        </div>
      </form>
    </div>
  )
}
