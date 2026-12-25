/**
 * Data Quality Page
 * Data quality monitoring and validation with backend API integration
 */
import { useState } from 'react'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Alert, AlertDescription, AlertTitle } from '@/shared/ui/alert'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Badge } from '@/components/ui/badge'
import { Skeleton } from '@/components/ui/skeleton'
import { Progress } from '@/components/ui/progress'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Dialog, DialogContent, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { AlertTriangle, CheckCircle, Search, RefreshCw, Shield, TrendingUp } from 'lucide-react'
import { apiClient } from '@/lib/api-client'
import { requireApiList } from '@/lib/api/core/envelope'
import { toast } from 'sonner'

interface QualityIssue {
  id: string
  // Mapped from API response
  entity?: string
  entityName?: string
  issueType?: string
  description?: string
  severity?: string

  // API raw fields
  type?: "error" | "warning" | "info"
  rule_id?: string
  field: string
  record_id?: string
  entity_type?: string
  message: string
  suggestion?: string
  status: string
  created_at?: string
}

interface QualityMetric {
  entity: string
  completeness: number
  totalRecords: number
  completeRecords: number
  issueCount: number
}

interface QualityStats {
  totalIssues: number
  openIssues: number
  resolvedIssues: number
  ignoredIssues: number
  resolutionRate: number
  bySeverity?: Record<string, number>
}

export function DataQuality() {
  const queryClient = useQueryClient()
  const [statusFilter, setStatusFilter] = useState<string>('all')
  const [severityFilter, setSeverityFilter] = useState<string>('all')
  const [entityFilter, setEntityFilter] = useState<string>('all')
  const [resolveDialogOpen, setResolveDialogOpen] = useState(false)
  const [selectedIssue, setSelectedIssue] = useState<QualityIssue | null>(null)
  const [resolveNotes, setResolveNotes] = useState('')

  // Fetch issues
  const { data: issues = [], isLoading: issuesLoading, error: issuesError } = useQuery({
    queryKey: ['qualityIssues', statusFilter, severityFilter, entityFilter],
    queryFn: async () => {
      const params: Record<string, string> = {}
      if (statusFilter !== 'all') params.status = statusFilter
      if (severityFilter !== 'all') params.severity = severityFilter
      if (entityFilter !== 'all') params.entity = entityFilter
      return apiClient.dataQualityService.getQualityIssues(params)
    },
    select: (response) => requireApiList<QualityIssue>(response?.data, 'quality issues'),
  })

  // Fetch metrics
  const { data: metrics = [], error: metricsError } = useQuery({
    queryKey: ['qualityMetrics'],
    queryFn: () => apiClient.dataQualityService.getQualityMetrics(),
    select: (data) => requireApiList<QualityMetric>(data, 'quality metrics'),
  })

  // Fetch overall score
  const { data: score, error: scoreError } = useQuery({
    queryKey: ['qualityScore'],
    queryFn: () => apiClient.dataQualityService.getQualityScore(),
    select: (data) => {
      if (typeof data?.score !== 'number' || typeof data?.completeness !== 'number') {
        throw new Error('Expected a quality score and completeness percentage from the server.')
      }
      return data
    },
  })

  // Fetch statistics
  const { data: stats, error: statsError } = useQuery<QualityStats>({
    queryKey: ['qualityStatistics'],
    queryFn: async () => {
      const response = await apiClient.dataQualityService.getDataQualityStatistics()
      const data = response?.data
      if (typeof data?.total_issues !== 'number' || typeof data.resolved_issues !== 'number') {
        throw new Error('Expected quality issue totals from the server.')
      }
      return {
        totalIssues: data.total_issues,
        openIssues: data.open_issues ?? 0,
        resolvedIssues: data.resolved_issues,
        ignoredIssues: data.ignored_issues ?? 0,
        resolutionRate: data.total_issues ? (data.resolved_issues / data.total_issues) * 100 : 0,
        bySeverity: data.bySeverity,
      }
    },
  })

  // Run validation mutation
  const runValidationMutation = useMutation({
    mutationFn: () => apiClient.dataQualityService.runDataValidation(),
    onSuccess: (data) => {
      queryClient.invalidateQueries({ queryKey: ['qualityIssues'] })
      queryClient.invalidateQueries({ queryKey: ['qualityMetrics'] })
      queryClient.invalidateQueries({ queryKey: ['qualityScore'] })
      toast.success(`Validation complete: ${data.recordsScanned} records scanned`)
    },
    onError: () => toast.error('Validation failed'),
  })

  // Resolve issue mutation
  const resolveIssueMutation = useMutation({
    mutationFn: ({ issueId, notes }: { issueId: string; notes: string }) => 
      apiClient.dataQualityService.resolveQualityIssue(issueId, 'Current User', notes),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['qualityIssues'] })
      queryClient.invalidateQueries({ queryKey: ['qualityScore'] })
      queryClient.invalidateQueries({ queryKey: ['qualityStatistics'] })
      setResolveDialogOpen(false)
      setSelectedIssue(null)
      setResolveNotes('')
      toast.success('Issue resolved')
    },
    onError: () => toast.error('Failed to resolve issue'),
  })

  // Ignore issue mutation
  const ignoreIssueMutation = useMutation({
    mutationFn: (issueId: string) => apiClient.dataQualityService.ignoreQualityIssue(issueId, 'Not applicable'),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['qualityIssues'] })
      toast.success('Issue ignored')
    },
    onError: () => toast.error('Failed to ignore issue'),
  })

  const loadError = issuesError ?? metricsError ?? scoreError ?? statsError
  if (loadError) {
    return (
      <Alert variant="destructive">
        <AlertTitle>Data Quality data is unavailable</AlertTitle>
        <AlertDescription>{loadError.message}</AlertDescription>
      </Alert>
    )
  }
  if (!score || !stats) {
    return <p role="status" className="text-muted-foreground">Loading data quality metrics…</p>
  }

  const getSeverityBadge = (severity: string) => {
    const styles: Record<string, string> = {
      low: 'bg-blue-100 text-blue-800',
      medium: 'bg-yellow-100 text-yellow-800',
      high: 'bg-orange-100 text-orange-800',
      critical: 'bg-red-100 text-red-800',
    }
    return styles[severity] || 'bg-gray-100 text-gray-800'
  }

  const getIssueTypeBadge = (type: string) => {
    const styles: Record<string, string> = {
      missing: 'bg-gray-100 text-gray-800',
      outlier: 'bg-orange-100 text-orange-800',
      duplicate: 'bg-purple-100 text-purple-800',
      invalid: 'bg-red-100 text-red-800',
      inconsistent: 'bg-yellow-100 text-yellow-800',
      orphan: 'bg-pink-100 text-pink-800',
    }
    return styles[type] || 'bg-gray-100 text-gray-800'
  }

  const getGradeColor = (grade: string) => {
    const colors: Record<string, string> = {
      A: 'from-green-500 to-emerald-600',
      B: 'from-blue-500 to-cyan-600',
      C: 'from-yellow-500 to-amber-600',
      D: 'from-orange-500 to-red-600',
      F: 'from-red-500 to-rose-600',
    }
    return colors[grade] || 'from-gray-500 to-slate-600'
  }

  const openResolveDialog = (issue: QualityIssue) => {
    setSelectedIssue(issue)
    setResolveDialogOpen(true)
  }

  return (
    <div className="space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Data Quality</h1>
          <p className="text-muted-foreground mt-1">Monitor and improve data quality</p>
        </div>
        <Button onClick={() => runValidationMutation.mutate()} disabled={runValidationMutation.isPending}>
          <RefreshCw className={`mr-2 h-4 w-4 ${runValidationMutation.isPending ? 'animate-spin' : ''}`} />
          {runValidationMutation.isPending ? 'Validating...' : 'Run Validation'}
        </Button>
      </div>

      {/* Overall Score */}
      <Card className={`bg-gradient-to-br ${getGradeColor(score.grade)} text-white`}>
        <CardContent className="pt-6">
          <div className="flex items-center justify-between">
            <div>
              <h2 className="text-xl font-semibold flex items-center gap-2">
                <Shield className="h-6 w-6" />
                Overall Data Quality Score
              </h2>
              <p className="text-white/80">Based on completeness and validation</p>
            </div>
            <div className="text-right">
              <div className="text-5xl font-bold">{score.score?.toFixed(1)}%</div>
              <Badge className="bg-white/20 text-white mt-2">Grade {score.grade}</Badge>
            </div>
          </div>
          <div className="mt-4 grid grid-cols-4 gap-4 text-center">
            <div>
              <p className="text-2xl font-bold">{score.completeness?.toFixed(1)}%</p>
              <p className="text-xs text-white/80">Completeness</p>
            </div>
            <div>
              <p className="text-2xl font-bold">{score.totalRecords?.toLocaleString()}</p>
              <p className="text-xs text-white/80">Total Records</p>
            </div>
            <div>
              <p className="text-2xl font-bold">{score.openIssues}</p>
              <p className="text-xs text-white/80">Open Issues</p>
            </div>
            <div>
                <div className="text-2xl font-bold">
                <div className="text-2xl font-bold">{Math.round(stats.resolutionRate || 0)}%</div>
                </div><p className="text-xs text-white/80">Resolution Rate</p>
            </div>
          </div>
        </CardContent>
      </Card>

      {/* Metrics by Entity */}
      <div className="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-7 gap-4">
        {metrics.map((metric) => (
          <Card key={metric.entity}>
            <CardContent className="pt-4">
              <div className="text-center">
                <p className="text-sm text-muted-foreground truncate">{metric.entity}</p>
                <p className="text-2xl font-bold mt-1">{metric.completeness}%</p>
                <Progress value={metric.completeness} className="mt-2 h-2" />
                <p className="text-xs text-muted-foreground mt-2">
                  {metric.issueCount > 0 ? (
                    <span className="text-orange-600">{metric.issueCount} issues</span>
                  ) : (
                    <span className="text-green-600">No issues</span>
                  )}
                </p>
              </div>
            </CardContent>
          </Card>
        ))}
      </div>

      <Tabs defaultValue="issues">
        <TabsList>
          <TabsTrigger value="issues">
            Issues ({issues.filter((i) => i.status === 'open').length})
          </TabsTrigger>
          <TabsTrigger value="metrics">Metrics</TabsTrigger>
          <TabsTrigger value="statistics">Statistics</TabsTrigger>
        </TabsList>

        <TabsContent value="issues" className="mt-6">
          <Card>
            <CardHeader>
              <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
                <div>
                  <CardTitle>Quality Issues</CardTitle>
                  <CardDescription>Data quality issues requiring attention</CardDescription>
                </div>
                <div className="flex gap-2 flex-wrap">
                  <Select value={statusFilter} onValueChange={setStatusFilter}>
                    <SelectTrigger className="w-[120px]"><SelectValue placeholder="Status" /></SelectTrigger>
                    <SelectContent>
                      <SelectItem value="all">All</SelectItem>
                      <SelectItem value="open">Open</SelectItem>
                      <SelectItem value="resolved">Resolved</SelectItem>
                      <SelectItem value="ignored">Ignored</SelectItem>
                    </SelectContent>
                  </Select>
                  <Select value={severityFilter} onValueChange={setSeverityFilter}>
                    <SelectTrigger className="w-[120px]"><SelectValue placeholder="Severity" /></SelectTrigger>
                    <SelectContent>
                      <SelectItem value="all">All</SelectItem>
                      <SelectItem value="critical">Critical</SelectItem>
                      <SelectItem value="high">High</SelectItem>
                      <SelectItem value="medium">Medium</SelectItem>
                      <SelectItem value="low">Low</SelectItem>
                    </SelectContent>
                  </Select>
                  <Select value={entityFilter} onValueChange={setEntityFilter}>
                    <SelectTrigger className="w-[130px]"><SelectValue placeholder="Entity" /></SelectTrigger>
                    <SelectContent>
                      <SelectItem value="all">All Entities</SelectItem>
                      <SelectItem value="Germplasm">Germplasm</SelectItem>
                      <SelectItem value="Observation">Observation</SelectItem>
                      <SelectItem value="Sample">Sample</SelectItem>
                      <SelectItem value="Location">Location</SelectItem>
                      <SelectItem value="Trial">Trial</SelectItem>
                    </SelectContent>
                  </Select>
                </div>
              </div>
            </CardHeader>
            <CardContent>
              {issuesLoading ? (
                <Skeleton className="h-48 w-full" />
              ) : issues.length === 0 ? (
                <div className="text-center py-8 text-muted-foreground">
                  <CheckCircle className="h-12 w-12 mx-auto mb-4 text-green-500" />
                  <p className="text-lg font-medium">No issues found</p>
                  <p className="text-sm">Your data quality is excellent!</p>
                </div>
              ) : (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <TableHead>Entity</TableHead>
                      <TableHead>Issue Type</TableHead>
                      <TableHead>Field</TableHead>
                      <TableHead>Description</TableHead>
                      <TableHead>Severity</TableHead>
                      <TableHead>Status</TableHead>
                      <TableHead>Actions</TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {issues.map((issue) => (
                      <TableRow key={issue.id}>
                        <TableCell>
                          <div>
                            <p className="font-medium">{issue.entity || issue.entity_type}</p>
                            <p className="text-xs text-muted-foreground">{issue.entityName || issue.record_id}</p>
                          </div>
                        </TableCell>
                        <TableCell>
                          <Badge className={getIssueTypeBadge(issue.issueType || issue.type || 'info')}>{issue.issueType || issue.type}</Badge>
                        </TableCell>
                        <TableCell className="font-mono text-sm">{issue.field}</TableCell>
                        <TableCell className="max-w-xs truncate">{issue.description || issue.message}</TableCell>
                        <TableCell>
                          <Badge className={getSeverityBadge(issue.severity || (issue.type === 'error' ? 'critical' : issue.type === 'warning' ? 'medium' : 'low'))}>{issue.severity || issue.type}</Badge>
                        </TableCell>
                        <TableCell>
                          <Badge variant={issue.status === 'open' ? 'destructive' : issue.status === 'resolved' ? 'default' : 'secondary'}>
                            {issue.status}
                          </Badge>
                        </TableCell>
                        <TableCell>
                          {issue.status === 'open' && (
                            <div className="flex gap-1">
                              <Button size="sm" variant="ghost" onClick={() => openResolveDialog(issue)}>
                                Resolve
                              </Button>
                              <Button size="sm" variant="ghost" onClick={() => ignoreIssueMutation.mutate(issue.id)}>
                                Ignore
                              </Button>
                            </div>
                          )}
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="metrics" className="mt-6">
          <Card>
            <CardHeader>
              <CardTitle>Detailed Metrics</CardTitle>
              <CardDescription>Data completeness by entity type</CardDescription>
            </CardHeader>
            <CardContent>
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>Entity</TableHead>
                    <TableHead>Total Records</TableHead>
                    <TableHead>Complete Records</TableHead>
                    <TableHead>Issues</TableHead>
                    <TableHead>Completeness</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {metrics.map((metric) => (
                    <TableRow key={metric.entity}>
                      <TableCell className="font-medium">{metric.entity}</TableCell>
                      <TableCell>{metric.totalRecords?.toLocaleString()}</TableCell>
                      <TableCell>{metric.completeRecords?.toLocaleString()}</TableCell>
                      <TableCell>
                        <Badge variant={metric.issueCount > 0 ? 'destructive' : 'secondary'}>
                          {metric.issueCount}
                        </Badge>
                      </TableCell>
                      <TableCell>
                        <div className="flex items-center gap-2">
                          <Progress value={metric.completeness} className="w-24 h-2" />
                          <span className="text-sm font-medium">{metric.completeness}%</span>
                        </div>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="statistics" className="mt-6">
          <div className="grid md:grid-cols-2 gap-6">
            <Card>
              <CardHeader>
                <CardTitle>Issue Statistics</CardTitle>
              </CardHeader>
              <CardContent>
                <div className="space-y-4">
                  <div className="flex justify-between items-center">
                    <span>Total Issues</span>
                    <span className="font-bold">{stats.totalIssues}</span>
                  </div>
                  <div className="flex justify-between items-center">
                    <span>Open Issues</span>
                    <span className="font-bold text-orange-600">{stats.openIssues}</span>
                  </div>
                  <div className="flex justify-between items-center">
                    <span>Resolved Issues</span>
                    <span className="font-bold text-green-600">{stats.resolvedIssues}</span>
                  </div>
                  <div className="flex justify-between items-center">
                    <span>Ignored Issues</span>
                    <span className="font-bold text-gray-600">{stats.ignoredIssues || 0}</span>
                  </div>
                  <div className="pt-4 border-t">
                    <div className="flex justify-between items-center">
                      <span className="font-medium">Resolution Rate</span>
                      <span className="font-bold text-lg">{stats.resolutionRate?.toFixed(1)}%</span>
                    </div>
                    <Progress value={stats.resolutionRate || 0} className="mt-2 h-3" />
                  </div>
                </div>
              </CardContent>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>Issues by Severity</CardTitle>
              </CardHeader>
              <CardContent>
                <div className="space-y-4">
                  {['critical', 'high', 'medium', 'low'].map(severity => (
                    <div key={severity} className="flex justify-between items-center">
                      <Badge className={getSeverityBadge(severity)}>{severity}</Badge>
                      <span className="font-bold">{stats.bySeverity?.[severity] || 0}</span>
                    </div>
                  ))}
                </div>
              </CardContent>
            </Card>
          </div>
        </TabsContent>
      </Tabs>

      {/* Resolve Dialog */}
      <Dialog open={resolveDialogOpen} onOpenChange={setResolveDialogOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Resolve Issue</DialogTitle>
          </DialogHeader>
          {selectedIssue && (
            <div className="space-y-4 pt-4">
              <div className="p-4 bg-muted rounded-lg">
                <p className="font-medium">{selectedIssue.entity}: {selectedIssue.entityName}</p>
                <p className="text-sm text-muted-foreground mt-1">{selectedIssue.description}</p>
              </div>
              <div>
                <Label>Resolution Notes</Label>
                <Input 
                  value={resolveNotes} 
                  onChange={e => setResolveNotes(e.target.value)} 
                  placeholder="Describe how the issue was resolved..."
                />
              </div>
              <Button 
                className="w-full" 
                onClick={() => resolveIssueMutation.mutate({ issueId: selectedIssue.id, notes: resolveNotes })}
                disabled={resolveIssueMutation.isPending}
              >
                {resolveIssueMutation.isPending ? 'Resolving...' : 'Mark as Resolved'}
              </Button>
            </div>
          )}
        </DialogContent>
      </Dialog>
    </div>
  )
}
