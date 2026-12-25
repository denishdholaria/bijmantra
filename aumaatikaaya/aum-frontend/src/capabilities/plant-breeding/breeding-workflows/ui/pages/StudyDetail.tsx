/**
 * Study Detail Page
 */

import { useQuery } from '@tanstack/react-query'
import { Link, useParams, useSearchParams } from 'react-router-dom'
import { studyService } from '@/capabilities/plant-breeding/breeding-workflows'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Skeleton } from '@/components/ui/skeleton'
import { StudyMeasurements } from '@/capabilities/plant-breeding/phenotyping/ui/components/StudyMeasurements'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'

export function StudyDetail() {
  const [params, setParams] = useSearchParams()
  const { studyDbId } = useParams<{ studyDbId: string }>()

  const { data, isLoading, error } = useQuery({
    queryKey: ['study', studyDbId],
    queryFn: () => studyService.getStudy(studyDbId!),
    enabled: !!studyDbId,
  })

  const study = data
  const locationId = study?.locationDbId ?? ''
  const seasonId = study?.seasonDbId ?? ''
  const location = useQuery({
    queryKey: ['study-location', locationId],
    queryFn: ({ signal }) => studyService.getLocation(locationId, signal),
    enabled: Boolean(locationId),
  })
  const season = useQuery({
    queryKey: ['study-season', seasonId],
    queryFn: ({ signal }) => studyService.getSeason(seasonId, signal),
    enabled: Boolean(seasonId),
  })

  if (isLoading) {
    return (
      <div className="max-w-5xl mx-auto space-y-6">
        <Skeleton className="h-20 w-full" />
        <Skeleton className="h-64 w-full" />
      </div>
    )
  }

  if (error || !study) {
    return (
      <div className="max-w-4xl mx-auto">
        <Card>
          <CardContent className="p-12 text-center">
            <div className="text-6xl mb-4">📊</div>
            <h2 className="text-2xl font-bold mb-2">Study Not Found</h2>
            <p className="text-muted-foreground mb-6">
              {error instanceof Error ? error.message : 'The study does not exist.'}
            </p>
            <Button asChild><Link to="/studies">← Back to Studies</Link></Button>
          </CardContent>
        </Card>
      </div>
    )
  }

  return (
    <div className="max-w-5xl mx-auto space-y-6 animate-fade-in">
      {/* Header */}
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-4">
        <div className="flex items-center gap-4">
          <Button variant="ghost" size="icon" asChild aria-label="Back to studies">
            <Link to="/studies">←</Link>
          </Button>
            <div>
              <h1 className="text-2xl lg:text-3xl font-bold">{study.studyName}</h1>
              <div className="flex gap-2 mt-1">
                {study.studyType && <Badge variant="secondary">{study.studyType}</Badge>}
              </div>
            </div>
        </div>
      </div>

      <Tabs value={params.get('view') === 'field' ? 'field' : 'overview'} onValueChange={view => {
        setParams(current => {
          const next = new URLSearchParams(current)
          next.set('view', view)
          return next
        }, { replace: true })
      }} className="w-full">
        <TabsList className="grid w-full grid-cols-2">
          <TabsTrigger value="overview">Overview</TabsTrigger>
          <TabsTrigger value="field">Field Measurements</TabsTrigger>
        </TabsList>

        <TabsContent value="overview" className="space-y-6 mt-6">
          <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
            <div className="lg:col-span-2 space-y-6">
              {study.studyDescription && (
                <Card>
                  <CardHeader><CardTitle>📝 Description</CardTitle></CardHeader>
                  <CardContent>
                    <p className="whitespace-pre-wrap">{study.studyDescription}</p>
                  </CardContent>
                </Card>
              )}
            </div>

            <div className="space-y-6">
              <Card>
                <CardHeader><CardTitle>Study Info</CardTitle></CardHeader>
                <CardContent className="space-y-4">
                  <div>
                    <dt className="text-sm font-semibold text-muted-foreground">Study ID</dt>
                    <dd className="font-mono text-sm bg-muted px-2 py-1 rounded mt-1">{study.studyDbId}</dd>
                  </div>
                  {study.trialDbId && (
                    <div>
                      <dt className="text-sm font-semibold text-muted-foreground">Trial</dt>
                      <dd className="mt-1 font-mono text-xs break-all">
                        <Link to={`/trials/${study.trialDbId}`} className="text-primary hover:underline">
                          {study.trialDbId}
                        </Link>
                      </dd>
                    </div>
                  )}
                  {study.locationDbId && (
                    <div>
                      <dt className="text-sm font-semibold text-muted-foreground">Location</dt>
                      <dd className="mt-1 text-sm break-words">
                        <Link to={`/locations/${study.locationDbId}`} className="text-primary hover:underline">
                          {location.data?.locationName ?? study.locationDbId}
                        </Link>
                      </dd>
                    </div>
                  )}
                  {study.seasonDbId && (
                    <div>
                      <dt className="text-sm font-semibold text-muted-foreground">Season</dt>
                      <dd className="mt-1 text-sm break-words">
                        {season.data?.seasonName ?? study.seasonDbId}
                        {season.data?.year != null && ` ${season.data.year}`}
                      </dd>
                    </div>
                  )}
                </CardContent>
              </Card>

            </div>
          </div>
        </TabsContent>

        <TabsContent value="field" className="mt-6">
          {study.trialDbId ? <StudyMeasurements
            key={study.studyDbId}
            studyId={study.studyDbId}
            studyCode={study.code}
            trialId={study.trialDbId}
          /> : (
            <p>Field measurements are available for studies linked to a trial.</p>
          )}
        </TabsContent>
      </Tabs>
    </div>
  )
}
