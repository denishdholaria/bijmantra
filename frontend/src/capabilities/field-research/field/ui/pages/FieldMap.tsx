/**
 * Field Map Page
 * Interactive field and plot visualization — repaired against current backend contract.
 * Backend: backend/app/api/bijmantra/field/field_map.py (GET /field-map/fields, /field-map/fields/{id}/plots, /field-map/summary)
 * Ownership: capabilities/field-research/field (ADR-004 §E, R7 D-F1)
 * Distinct contract: FieldMapField/FieldMapPlot/FieldMapSummary — not BrAPI Field/Plot (domain/types.ts) nor agronomy Field.
 */
import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Button } from '@/components/ui/button'
import { Badge } from '@/components/ui/badge'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Input } from '@/components/ui/input'
import { Skeleton } from '@/components/ui/skeleton'
import { Map, Layers, Maximize2, Download, Search, MapPin, Grid3X3 } from 'lucide-react'
import { apiClient } from '@/lib/api-client'
import type { FieldMapField, FieldMapPlot, FieldMapSummary } from '@/capabilities/field-research/field/data/field-map'
import { GoogleMapWrapper } from '@/components/maps/GoogleMapWrapper'

export function FieldMap() {
  const [selectedField, setSelectedField] = useState<string | null>(null)
  const [mapLayer, setMapLayer] = useState('satellite')
  const [searchQuery, setSearchQuery] = useState('')

  // Fetch fields — verified backend: GET /api/v2/field-map/fields?search=&page=&page_size=
  const { data: fieldsResponse, isLoading: fieldsLoading } = useQuery({
    queryKey: ['fields', searchQuery],
    queryFn: () => apiClient.fieldMapService.getFields({
      search: searchQuery || undefined,
    }),
  })

  // Fetch summary — verified backend: GET /api/v2/field-map/summary
  const { data: summary } = useQuery({
    queryKey: ['fieldMapSummary'],
    queryFn: () => apiClient.fieldMapService.getSummary(),
  })

  // Fetch plots for selected field — verified backend: GET /api/v2/field-map/fields/{id}/plots
  const { data: plotsResponse, isLoading: plotsLoading } = useQuery({
    queryKey: ['fieldPlots', selectedField],
    queryFn: () => selectedField ? apiClient.fieldMapService.getPlots(selectedField) : Promise.resolve({ data: [] as FieldMapPlot[], total: 0, page: 1, page_size: 50 }),
    enabled: !!selectedField,
  })

  const fields: FieldMapField[] = (fieldsResponse as { data?: FieldMapField[] })?.data ?? (Array.isArray(fieldsResponse) ? (fieldsResponse as unknown as FieldMapField[]) : []) ?? []
  // Defensive unwrap for summary shape
  const summaryData = summary as FieldMapSummary | undefined
  const plots: FieldMapPlot[] = (plotsResponse as { data?: FieldMapPlot[] })?.data ?? (Array.isArray(plotsResponse) ? (plotsResponse as unknown as FieldMapPlot[]) : []) ?? []

  const selectedFieldData = fields.find(f => f.id === selectedField)

  return (
    <div className="space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Field Map</h1>
          <p className="text-muted-foreground mt-1">Interactive field and plot visualization</p>
        </div>
        <div className="flex gap-2 flex-wrap">
          <Select value={mapLayer} onValueChange={setMapLayer}>
            <SelectTrigger className="w-[130px]"><SelectValue /></SelectTrigger>
            <SelectContent>
              <SelectItem value="satellite">Satellite</SelectItem>
              <SelectItem value="terrain">Terrain</SelectItem>
              <SelectItem value="hybrid">Hybrid</SelectItem>
            </SelectContent>
          </Select>
          <Button variant="outline"><Download className="mr-2 h-4 w-4" />Export</Button>
        </div>
      </div>

      {/* Stats — backend summary: total_fields, total_trials, total_plots */}
      <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
        <Card>
          <CardContent className="pt-4 text-center">
            <p className="text-2xl font-bold">{summaryData?.total_fields ?? fields.length}</p>
            <p className="text-xs text-muted-foreground">Total Fields</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-4 text-center">
            <p className="text-2xl font-bold">{summaryData?.total_trials ?? '-'}</p>
            <p className="text-xs text-muted-foreground">Total Trials</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-4 text-center">
            <p className="text-2xl font-bold">{summaryData?.total_plots?.toLocaleString() ?? '-'}</p>
            <p className="text-xs text-muted-foreground">Total Plots</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-4 text-center">
            <p className="text-2xl font-bold text-green-600">{fields.length}</p>
            <p className="text-xs text-muted-foreground">Fields Loaded</p>
          </CardContent>
        </Card>
      </div>

      {/* Filters — only search (station/status removed: backend does not support) */}
      <div className="flex gap-4 flex-wrap">
        <div className="relative flex-1 min-w-[200px]">
          <Search className="absolute left-3 top-1/2 -translate-y-1/2 h-4 w-4 text-muted-foreground" />
          <Input className="pl-10" placeholder="Search fields..." value={searchQuery} onChange={e => setSearchQuery(e.target.value)} />
        </div>
      </div>

      <div className="grid gap-6 lg:grid-cols-4">
        {/* Map View */}
        <Card className="lg:col-span-3">
          <CardContent className="p-0 relative h-[500px]">
             {/* Google Map Background */}
            <div className="absolute inset-0 z-0">
               <GoogleMapWrapper height="100%" />
            </div>

            {/* Overlay Content */}
            <div className="relative z-10 w-full h-full pointer-events-none p-6 flex flex-col items-center justify-center">
              {selectedFieldData ? (
                <div className="bg-background/95 backdrop-blur-sm p-6 rounded-xl shadow-lg border max-w-md w-full pointer-events-auto">
                  <div className="text-center">
                    <MapPin className="h-12 w-12 mx-auto mb-4 text-primary" />
                    <h3 className="text-xl font-bold">{selectedFieldData.name}</h3>
                    <p className="text-muted-foreground">{[selectedFieldData.locationType, selectedFieldData.country].filter(Boolean).join(' • ') || 'Field'}</p>
                    <div className="mt-4 grid grid-cols-2 gap-4 text-sm">
                      <div className="p-2 bg-accent/50 rounded">
                        <p className="font-medium">{selectedFieldData.country ?? '—'}</p>
                        <p className="text-xs text-muted-foreground">Country</p>
                      </div>
                      <div className="p-2 bg-accent/50 rounded">
                        <p className="font-medium">{selectedFieldData.trials}</p>
                        <p className="text-xs text-muted-foreground">Trials</p>
                      </div>
                      <div className="p-2 bg-accent/50 rounded">
                        <p className="font-medium">{selectedFieldData.locationType ?? '—'}</p>
                        <p className="text-xs text-muted-foreground">Type</p>
                      </div>
                      <div className="p-2 bg-accent/50 rounded">
                        <p className="font-medium">{selectedFieldData.id}</p>
                        <p className="text-xs text-muted-foreground">Field ID</p>
                      </div>
                    </div>
                    {plotsLoading ? (
                      <Skeleton className="h-32 w-full mt-4" />
                    ) : plots && plots.length > 0 ? (
                      <div className="mt-4 text-left">
                        <p className="text-sm font-medium mb-2">Plot Grid ({plots.length} plots)</p>
                        <div className="flex flex-wrap gap-1 justify-center max-h-32 overflow-auto p-1">
                          {plots.slice(0, 50).map((plot) => (
                            <div
                              key={plot.id}
                              className="w-4 h-4 rounded-sm bg-green-500"
                              title={`Plot ${plot.name}: ${plot.observationLevel ?? plot.entryType ?? ''}`}
                            />
                          ))}
                          {plots.length > 50 && <span className="text-xs text-muted-foreground">+{plots.length - 50} more</span>}
                        </div>
                      </div>
                    ) : null}
                  </div>
                </div>
              ) : (
                <div className="text-center bg-background/80 backdrop-blur-sm p-6 rounded-xl shadow-sm border pointer-events-auto">
                  <Map className="h-16 w-16 mx-auto mb-4 text-muted-foreground" />
                  <p className="font-medium">Select a field to view details</p>
                  <p className="text-sm text-muted-foreground">Map visualization initialized</p>
                </div>
              )}
            </div>

            <div className="absolute top-4 right-4 flex flex-col gap-2 z-20 pointer-events-auto">
                <Button variant="secondary" size="icon" aria-label="Fullscreen"><Maximize2 className="h-4 w-4" /></Button>
                <Button variant="secondary" size="icon" aria-label="Toggle layers"><Layers className="h-4 w-4" /></Button>
                <Button variant="secondary" size="icon" aria-label="Show grid"><Grid3X3 className="h-4 w-4" /></Button>
            </div>
          </CardContent>
        </Card>

        {/* Field List */}
        <div className="space-y-4">
          <Card>
            <CardHeader className="pb-2"><CardTitle className="text-lg">Fields</CardTitle></CardHeader>
            <CardContent className="p-0">
              {fieldsLoading ? (
                <div className="p-4 space-y-2">
                  <Skeleton className="h-16 w-full" />
                  <Skeleton className="h-16 w-full" />
                  <Skeleton className="h-16 w-full" />
                </div>
              ) : (
                <div className="divide-y max-h-[400px] overflow-auto">
                  {fields.map((field) => (
                    <div
                      key={field.id}
                      className={`p-3 cursor-pointer hover:bg-accent transition-colors ${selectedField === field.id ? 'bg-accent' : ''}`}
                      onClick={() => setSelectedField(field.id)}
                    >
                      <div className="flex items-center justify-between">
                        <div>
                          <p className="font-medium">{field.name}</p>
                          <p className="text-xs text-muted-foreground">{[field.locationType, field.country].filter(Boolean).join(' • ') || field.id} • {field.trials} trials</p>
                        </div>
                        <Badge variant="outline">{field.trials} trials</Badge>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  )
}
