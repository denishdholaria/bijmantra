import { useState, type FormEvent } from 'react'
import { Link, useNavigate, useSearchParams } from 'react-router-dom'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { studyService } from '../../data/studyService'
import type { StudyCreateInput } from '../../domain/types'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'

export function StudyForm() {
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const [params] = useSearchParams()
  const [trial, setTrial] = useState(params.get('trialId') ?? '')
  const trials = useQuery({
    queryKey: ['trials', 'study-options'],
    queryFn: ({ signal }) => studyService.listReferences<{ trialDbId: string; trialName: string }>('trials', signal),
  })
  const locations = useQuery({
    queryKey: ['locations', 'study-options'],
    queryFn: ({ signal }) => studyService.listReferences<{ locationDbId: string; locationName: string }>('locations', signal),
  })
  const seasons = useQuery({
    queryKey: ['seasons', 'study-options'],
    queryFn: ({ signal }) => studyService.listReferences<{ seasonDbId: string; seasonName: string; year?: number }>('seasons', signal),
  })
  const validTrial = trials.data?.some(option => option.trialDbId === trial)
  const save = useMutation({
    mutationFn: (input: StudyCreateInput) => studyService.createStudy(input),
    onSuccess: study => {
      void queryClient.invalidateQueries({ queryKey: ['studies'] })
      navigate(`/studies/${study.studyDbId}`)
    },
  })

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (!validTrial || save.isPending) return
    const form = new FormData(event.currentTarget)
    const field = (name: string) => String(form.get(name) ?? '').trim()
    if (!field('code') || !field('name')) return
    save.mutate({
      code: field('code'), studyName: field('name'), trialDbId: trial,
      locationDbId: field('location'), seasonDbId: field('season'),
      studyType: field('type') || undefined, studyDescription: field('description') || undefined,
      layoutRefs: field('layout').split(',').map(ref => ref.trim()).filter(Boolean),
    })
  }

  return <Card className="mx-auto max-w-3xl">
    <CardHeader><CardTitle>Create New Study</CardTitle></CardHeader>
    <CardContent>
      <form onSubmit={submit} className="space-y-5">
        <div><Label htmlFor="study-code">Study Code</Label><Input id="study-code" name="code" maxLength={128} required /></div>
        <div><Label htmlFor="study-name">Study Name</Label><Input id="study-name" name="name" required /></div>
        <div>
          <Label htmlFor="study-trial">Trial</Label>
          <select id="study-trial" required value={validTrial ? trial : ''} onChange={event => setTrial(event.target.value)} className="h-10 w-full rounded-md border border-input bg-background px-3">
            <option value="">Select a trial</option>
            {trials.data?.map(option => <option key={option.trialDbId} value={option.trialDbId}>{option.trialName}</option>)}
          </select>
          {trials.isError && <p role="alert">Unable to load trials.</p>}
          {trials.isSuccess && trial && !validTrial && <p role="alert">Choose a trial from your organization.</p>}
        </div>
        <div>
          <Label htmlFor="study-location">Location (optional)</Label>
          <select id="study-location" name="location" className="h-10 w-full rounded-md border border-input bg-background px-3">
            <option value="">Select a location</option>
            {locations.data?.map(option => <option key={option.locationDbId} value={option.locationDbId}>{option.locationName}</option>)}
          </select>
          {locations.isError && <p role="alert">Unable to load locations.</p>}
        </div>
        <div>
          <Label htmlFor="study-season">Season (optional)</Label>
          <select id="study-season" name="season" className="h-10 w-full rounded-md border border-input bg-background px-3">
            <option value="">Select a season</option>
            {seasons.data?.map(option => <option key={option.seasonDbId} value={option.seasonDbId}>{option.seasonName}{option.year ? ` ${option.year}` : ''}</option>)}
          </select>
          {seasons.isError && <p role="alert">Unable to load seasons.</p>}
        </div>
        <div><Label htmlFor="study-type">Study Type (optional)</Label><Input id="study-type" name="type" /></div>
        <div><Label htmlFor="study-description">Description (optional)</Label><Textarea id="study-description" name="description" /></div>
        <div><Label htmlFor="study-layout">Layout Refs (optional, comma-separated)</Label><Input id="study-layout" name="layout" /></div>
        {save.isError && <p role="alert" className="text-destructive">{save.error.message}</p>}
        <div className="flex gap-3">
          <Button type="submit" disabled={!validTrial || save.isPending}>{save.isPending ? 'Creating…' : 'Create Study'}</Button>
          <Button asChild variant="outline"><Link to="/studies">Cancel</Link></Button>
        </div>
      </form>
    </CardContent>
  </Card>
}
