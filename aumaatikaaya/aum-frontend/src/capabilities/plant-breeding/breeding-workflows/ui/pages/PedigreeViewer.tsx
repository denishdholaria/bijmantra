import React, { useState } from 'react'
import { Link } from 'react-router-dom'
import { useQuery } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Label } from '@/components/ui/label'
import { Loader2, RefreshCw, GitGraph, ArrowRight, ArrowDown } from 'lucide-react'
import { accessionCatalogReader } from '@/capabilities/seed-bank'
import { recordedPedigree, lineageKey, type PedigreeNode } from '../../data/crossLineage'
import { toast } from 'sonner'
import { PedigreeGraph } from '@/components/pedigree/PedigreeGraph'
import { Slider } from '@/components/ui/slider'
export function PedigreeViewer() {
  const [selectedGermplasm, setSelectedGermplasm] = useState<string>('')
  const [generations, setGenerations] = useState(3)
  const [viewMode, setViewMode] = useState<'tree' | 'table' | 'graph'>('tree')
  const [graphDirection, setGraphDirection] = useState<'TB' | 'LR'>('TB')
  const [search, setSearch] = useState('')
  const catalogue = useQuery({
    queryKey: [...lineageKey, 'viewer', search],
    queryFn: () => accessionCatalogReader.list(search, 50, 0),
  })
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: [...lineageKey, 'tree', selectedGermplasm, generations],
    queryFn: ({ signal }) => recordedPedigree(selectedGermplasm, generations, signal),
    enabled: Boolean(selectedGermplasm),
  })
  const pedigree = data?.tree

  const renderTreeNode = (node: PedigreeNode, depth: number = 0): React.ReactNode => {
    const indent = depth * 40
    const colors = [
      'bg-green-100 border-green-500 dark:bg-green-900/20 dark:border-green-700',
      'bg-blue-100 border-blue-500 dark:bg-blue-900/20 dark:border-blue-700',
      'bg-purple-100 border-purple-500 dark:bg-purple-900/20 dark:border-purple-700',
      'bg-orange-100 border-orange-500 dark:bg-orange-900/20 dark:border-orange-700'
    ]
    const colorClass = colors[depth % colors.length]
    
    return (
      <div key={node.id} className="relative">
        <div 
          className={`p-3 rounded-lg border-2 ${colorClass} mb-2 inline-block min-w-[180px]`}
          style={{ marginLeft: `${indent}px` }}
        >
          <p className="font-semibold text-sm">{node.name}</p>
          <p className="text-xs text-muted-foreground">{node.id}</p>
          <Badge variant="outline" className="mt-1 text-xs">Gen {node.generation} · {node.type}</Badge>
        </div>
        {depth < generations - 1 && (
          <div className="ml-4">
            {node.sire && renderTreeNode(node.sire, depth + 1)}
            {node.dam && renderTreeNode(node.dam, depth + 1)}
          </div>
        )}
      </div>
    )
  }

  const flattenPedigree = (node: PedigreeNode, list: PedigreeNode[] = []): PedigreeNode[] => {
    list.push(node)
    if (node.sire) flattenPedigree(node.sire, list)
    if (node.dam) flattenPedigree(node.dam, list)
    return list
  }

  return (
    <div className="space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Pedigree Viewer</h1>
          <Link className="text-sm underline" to="/crosses/lineage">View Recorded Cross Pedigrees</Link>
          <p className="text-muted-foreground mt-1">Visualize germplasm ancestry</p>
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-4 gap-6">
        {/* Controls */}
        <Card>
          <CardHeader>
            <CardTitle>Controls</CardTitle>
            <CardDescription>Configure visualization</CardDescription>
          </CardHeader>
          <CardContent className="space-y-6">
            <div className="space-y-2">
              <Label htmlFor="accession-search">Search accessions</Label>
              <input id="accession-search" className="w-full rounded border p-2" value={search}
                onChange={event => { setSearch(event.target.value); setSelectedGermplasm('') }} />
              <Label htmlFor="accession">Germplasm</Label>
              <select id="accession" className="w-full rounded border bg-background p-2" value={selectedGermplasm}
                onChange={event => setSelectedGermplasm(event.target.value)}>
                <option value="">Select an accession</option>
                {catalogue.data?.data.map(g => <option key={g.id} value={g.id}>{g.number} {g.name}</option>)}
              </select>
              {catalogue.isError && <p role="alert">Could not load accessions. <Button onClick={() => void catalogue.refetch()}>Retry</Button></p>}
              {catalogue.data?.data.length === 0 && <p>No matching accessions.</p>}
              {(catalogue.data?.pagination.total ?? 0) > 50 && <p>Showing the first 50 matches. Refine your search.</p>}
            </div>

            <div className="space-y-4">
              <div className="flex justify-between">
                <Label>Generations: {generations}</Label>
              </div>
              <Slider
                value={[generations]}
                min={1}
                max={5}
                step={1}
                onValueChange={(vals) => setGenerations(vals[0])}
              />
            </div>

            <div className="space-y-2">
              <Label>View Mode</Label>
              <div className="flex gap-2">
                <Button
                  size="sm"
                  variant={viewMode === 'tree' ? 'default' : 'outline'}
                  onClick={() => setViewMode('tree')}
                  className="flex-1"
                >
                  🌳 Tree
                </Button>
                <Button
                  size="sm"
                  variant={viewMode === 'table' ? 'default' : 'outline'}
                  onClick={() => setViewMode('table')}
                  className="flex-1"
                >
                  📋 Table
                </Button>
                <Button
                  size="sm"
                  variant={viewMode === 'graph' ? 'default' : 'outline'}
                  onClick={() => setViewMode('graph')}
                  className="flex-1"
                >
                  <GitGraph className="w-4 h-4 mr-1" /> Graph
                </Button>
              </div>
            </div>

            {viewMode === 'graph' && (
              <div className="space-y-2">
                 <Label>Graph Direction</Label>
                 <div className="flex gap-2">
                    <Button
                        size="sm"
                        variant={graphDirection === 'TB' ? 'default' : 'outline'}
                        onClick={() => setGraphDirection('TB')}
                        className="flex-1"
                    >
                        <ArrowDown className="w-4 h-4 mr-1" /> Top-Bottom
                    </Button>
                    <Button
                        size="sm"
                        variant={graphDirection === 'LR' ? 'default' : 'outline'}
                        onClick={() => setGraphDirection('LR')}
                        className="flex-1"
                    >
                        <ArrowRight className="w-4 h-4 mr-1" /> Left-Right
                    </Button>
                 </div>
              </div>
            )}

            <Button onClick={() => void refetch()} className="w-full" disabled={!selectedGermplasm || isLoading}>
              {isLoading ? <Loader2 className="w-4 h-4 mr-2 animate-spin" /> : <RefreshCw className="mr-2 h-4 w-4" />} Reload Pedigree
            </Button>
          </CardContent>
        </Card>

        {/* Pedigree Display */}
        <Card className="lg:col-span-3 min-h-[500px]">
          <CardHeader>
            <CardTitle>Pedigree {viewMode === 'tree' ? 'Tree' : viewMode === 'table' ? 'Table' : 'Graph'}</CardTitle>
            <CardDescription>
              {pedigree ? `Showing ancestry for ${pedigree.name}` : 'Select a germplasm to view pedigree'}
            </CardDescription>
          </CardHeader>
          <CardContent>
            {data && !error && <p className="mb-3">Recorded offspring: {data.progeny.length}</p>}
            {error ? <p role="alert">{error.message}</p> : isLoading ? (
              <div className="flex items-center justify-center py-12">
                <Loader2 className="w-8 h-8 animate-spin text-muted-foreground" />
              </div>
            ) : !pedigree ? (
              <div className="text-center py-12 text-muted-foreground">
                <span className="text-4xl">🌳</span>
                <p className="mt-2">{selectedGermplasm ? 'No recorded parents or offspring for this accession.' : 'Select an accession to see its pedigree.'}</p>
              </div>
            ) : viewMode === 'tree' ? (
              <div className="overflow-x-auto p-4">
                {renderTreeNode(pedigree)}
              </div>
            ) : viewMode === 'table' ? (
              <div className="overflow-x-auto">
                <table className="w-full text-sm">
                  <thead>
                    <tr className="border-b">
                      <th className="text-left p-2">ID</th>
                      <th className="text-left p-2">Name</th>
                      <th className="text-left p-2">Generation</th>
                      <th className="text-left p-2">Type</th>
                    </tr>
                  </thead>
                  <tbody>
                    {flattenPedigree(pedigree).map((node, index) => (
                      <tr key={index} className="border-b hover:bg-muted/50">
                        <td className="p-2 font-mono text-xs">{node.id}</td>
                        <td className="p-2">{node.name}</td>
                        <td className="p-2">
                          <Badge variant="outline">Gen {node.generation} · {node.type}</Badge>
                        </td>
                        <td className="p-2 capitalize">{node.type}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : (
                <div className="w-full h-full min-h-[600px]">
                    <PedigreeGraph
                        data={pedigree}
                        direction={graphDirection}
                        onNodeClick={(id) => toast.info(`Clicked node: ${id}`)}
                    />
                </div>
            )}
          </CardContent>
        </Card>
      </div>

      {/* Legend - Only show for tree/graph */}
      {viewMode !== 'table' && (
      <Card>
        <CardHeader>
          <CardTitle>Legend</CardTitle>
        </CardHeader>
        <CardContent>
          <div className="flex flex-wrap gap-4">
            <div className="flex items-center gap-2">
              <div className="w-4 h-4 bg-green-100 border-2 border-green-500 rounded"></div>
              <span className="text-sm">Generation 0 (Target)</span>
            </div>
            {/* Add more specific legend items for Graph if needed */}
             <div className="flex items-center gap-2">
              <div className="w-4 h-4 bg-emerald-500 rounded"></div>
              <span className="text-sm">Graph Node</span>
            </div>
          </div>
        </CardContent>
      </Card>
      )}
    </div>
  )
}
