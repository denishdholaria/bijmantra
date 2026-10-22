/**
 * Study Detail Page
 */

import { useQuery } from '@tanstack/react-query'
import { Link, useParams } from 'react-router-dom'
import { studyService } from '@/capabilities/plant-breeding/breeding-workflows'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Skeleton } from '@/components/ui/skeleton'
import { CalendarDays } from 'lucide-react'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'

export function StudyDetail() {
  const { studyDbId } = useParams<{ studyDbId: string }>()

  const { data, isLoading, error } = useQuery({
    queryKey: ['study', studyDbId],
    queryFn: () => studyService.getStudy(studyDbId!),
    enabled: !!studyDbId,
  })

  const study = data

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

      <Tabs defaultValue="overview" className="w-full">
        <TabsList className="grid w-full grid-cols-3">
          <TabsTrigger value="overview">Overview</TabsTrigger>
          <TabsTrigger value="observations">Observations</TabsTrigger>
          <TabsTrigger value="germplasm">Germplasm</TabsTrigger>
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
                      <dd className="mt-1 font-mono text-xs break-all">
                        <Link to={`/locations/${study.locationDbId}`} className="text-primary hover:underline">
                          {study.locationDbId}
                        </Link>
                      </dd>
                    </div>
                  )}
                  {study.seasonDbId && (
                    <div>
                      <dt className="text-sm font-semibold text-muted-foreground">Season</dt>
                      <dd className="mt-1 font-mono text-xs break-all">{study.seasonDbId}</dd>
                    </div>
                  )}
                </CardContent>
              </Card>

              <Card>
                <CardHeader><CardTitle>Quick Actions</CardTitle></CardHeader>
                <CardContent className="space-y-2">
                  <Button variant="outline" className="w-full">📊 Record Observations</Button>
                  <Button variant="outline" className="w-full">📥 Export Data</Button>
                </CardContent>
              </Card>
            </div>
          </div>
        </TabsContent>

        <TabsContent value="observations" className="mt-6">
          <Card>
            <CardContent className="p-12 text-center">
              <div className="text-6xl mb-4">📊</div>
              <h3 className="text-xl font-bold mb-2">No Observations Yet</h3>
              <p className="text-muted-foreground mb-4">Start recording phenotypic observations for this study</p>
              <Button aria-label="Add Observation">➕ Add Observation</Button>
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="germplasm" className="mt-6">
          <Card>
            <CardContent className="p-12 text-center">
              <div className="text-6xl mb-4">🌱</div>
              <h3 className="text-xl font-bold mb-2">No Germplasm Assigned</h3>
              <p className="text-muted-foreground mb-4">Assign germplasm entries to this study</p>
              <Button aria-label="Add Germplasm">➕ Add Germplasm</Button>
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>
    </div>
  )
}
