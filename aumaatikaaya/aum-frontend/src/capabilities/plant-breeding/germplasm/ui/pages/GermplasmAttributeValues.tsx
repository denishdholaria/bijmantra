/**
 * Germplasm Attribute Values Page - BrAPI Germplasm Module
 * Manage attribute values for germplasm entries
 */
import { useState, useMemo } from 'react'
import { useQuery, useQueryClient, useMutation } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Badge } from '@/components/ui/badge'
import { Skeleton } from '@/components/ui/skeleton'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import {
  AlertDialog, AlertDialogAction, AlertDialogCancel, AlertDialogContent,
  AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Label } from '@/components/ui/label'
import { toast } from 'sonner'
import { apiClient } from '@/lib/api-client'

interface AttributeValue {
  attributeValueDbId: string
  germplasmDbId: string
  germplasmName: string
  attributeDbId: string
  attributeName: string
  value: string
  determinedDate?: string | null
}

export function GermplasmAttributeValues() {
  const [search, setSearch] = useState('')
  const [germplasmFilter, setGermplasmFilter] = useState<string>('all')
  const [attributeFilter, setAttributeFilter] = useState<string>('all')
  const [isAddOpen, setIsAddOpen] = useState(false)
  const [dialogMode, setDialogMode] = useState<'add' | 'edit'>('add')
  const [editingId, setEditingId] = useState<string | null>(null)
  const [newValue, setNewValue] = useState({ germplasmDbId: '', attributeDbId: '', value: '', determinedDate: '' })
  const [formError, setFormError] = useState<string | null>(null)
  const [deleteTarget, setDeleteTarget] = useState<AttributeValue | null>(null)
  const [deleteError, setDeleteError] = useState<string | null>(null)
  const queryClient = useQueryClient()

  // Fetch germplasm to build filter options
  const { data: germplasmData, isLoading: germplasmLoading, isError: germplasmError } = useQuery({
    queryKey: ['germplasm', 'all'],
    queryFn: () => apiClient.germplasmService.getGermplasm(0, 100),
  })

  // Attribute catalogue (identity source for the selector). attributeDbId is the
  // stable identity; observation variables are a separate model with no production
  // mapping to attributes and are intentionally not used here (identity ruling).
  const { data: attributesData, isLoading: attributesLoading, isError: attributesError } = useQuery({
    queryKey: ['attributes', 'catalogue'],
    queryFn: () => apiClient.germplasmAttributesService.getAttributes({ pageSize: 100 }),
  })

  // Attribute values read (production BrAPI). germplasmFilter and attributeFilter
  // are backend-backed (germplasmDbId, attributeDbId); search refines the fetched
  // page locally (documented behavior).
  const { data: valuesData, isLoading: valuesLoading, isError: valuesError } = useQuery({
    queryKey: ['attribute-values', germplasmFilter, attributeFilter],
    queryFn: () => apiClient.germplasmAttributesService.getAttributeValues({
      germplasmDbId: germplasmFilter !== 'all' ? germplasmFilter : undefined,
      attributeDbId: attributeFilter !== 'all' ? attributeFilter : undefined,
      page: 0,
      pageSize: 100,
    }),
  })

  const fetchedValues: AttributeValue[] = valuesData?.result ?? []
  // search stays a local refinement over the fetched page (documented behavior).
  const values = useMemo(() => {
    const q = search.trim().toLowerCase()
    if (!q) return fetchedValues
    return fetchedValues.filter((av) => (
      av.germplasmName.toLowerCase().includes(q) ||
      av.attributeName.toLowerCase().includes(q) ||
      av.value.toLowerCase().includes(q)
    ))
  }, [fetchedValues, search])
  const isLoading = germplasmLoading || attributesLoading || valuesLoading

  // Build filter options from real data
  const germplasm = useMemo(() => {
    const data = germplasmData?.result?.data || []
    return data.map((g: { germplasmDbId: string; germplasmName: string }) => ({ id: g.germplasmDbId, name: g.germplasmName }))
  }, [germplasmData])

  const attributes = useMemo(() => {
    const data = attributesData?.result?.data || []
    return data.map((a: { attributeDbId: string; attributeName: string }) => ({ id: a.attributeDbId, name: a.attributeName }))
  }, [attributesData])

  const createMutation = useMutation({
    mutationFn: (data: {
      germplasmDbId: string;
      germplasmName?: string;
      attributeDbId: string;
      attributeName?: string;
      value: string;
      determinedDate?: string;
    }) => apiClient.germplasmAttributesService.createAttributeValue(data),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['attribute-values', germplasmFilter, attributeFilter] })
      closeDialog()
      toast.success('Attribute value added')
    },
    onError: (err: unknown) => {
      setFormError(err instanceof Error ? err.message : 'Failed to add attribute value.')
    },
  })

  const updateMutation = useMutation({
    mutationFn: (args: {
      attributeValueDbId: string;
      value?: string;
      determinedDate?: string;
    }) => apiClient.germplasmAttributesService.updateAttributeValue(args.attributeValueDbId, {
      value: args.value,
      determinedDate: args.determinedDate,
    }),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['attribute-values', germplasmFilter, attributeFilter] })
      closeDialog()
      toast.success('Attribute value updated')
    },
    onError: (err: unknown) => {
      setFormError(err instanceof Error ? err.message : 'Failed to update attribute value.')
    },
  })

  const closeDialog = () => {
    setIsAddOpen(false)
    setDialogMode('add')
    setEditingId(null)
    setNewValue({ germplasmDbId: '', attributeDbId: '', value: '', determinedDate: '' })
    setFormError(null)
  }

  const openAdd = () => {
    setDialogMode('add')
    setEditingId(null)
    setNewValue({ germplasmDbId: '', attributeDbId: '', value: '', determinedDate: '' })
    setFormError(null)
    setIsAddOpen(true)
  }

  const handleAdd = () => {
    const value = newValue.value.trim()
    if (dialogMode === 'edit') {
      if (!editingId) {
        setFormError('No attribute value selected for editing.')
        return
      }
      if (!value) {
        setFormError('Value is required.')
        return
      }
      setFormError(null)
      // Identity (germplasm/attribute) is immutable: PUT accepts only
      // value/determinedDate/additionalInfo, so only those are sent.
      updateMutation.mutate({
        attributeValueDbId: editingId,
        value,
        determinedDate: newValue.determinedDate || undefined,
      })
      return
    }
    const germplasmDbId = newValue.germplasmDbId.trim()
    const attributeDbId = newValue.attributeDbId.trim()
    if (!germplasmDbId || !attributeDbId || !value) {
      setFormError('Germplasm, attribute, and value are required.')
      return
    }
    setFormError(null)
    const selectedGermplasm = germplasm.find((g) => g.id === germplasmDbId)
    const selectedAttribute = attributes.find((a) => a.id === attributeDbId)
    createMutation.mutate({
      germplasmDbId,
      germplasmName: selectedGermplasm?.name,
      attributeDbId,
      attributeName: selectedAttribute?.name,
      value,
      determinedDate: newValue.determinedDate || undefined,
    })
  }

  const handleEdit = (row: AttributeValue) => {
    setDialogMode('edit')
    setEditingId(row.attributeValueDbId)
    setNewValue({
      germplasmDbId: row.germplasmDbId,
      attributeDbId: row.attributeDbId,
      value: row.value,
      determinedDate: row.determinedDate ?? '',
    })
    setFormError(null)
    setIsAddOpen(true)
  }

  const handleDelete = (row: AttributeValue) => {
    setDeleteTarget(row)
    setDeleteError(null)
  }

  const deleteMutation = useMutation({
    mutationFn: (attributeValueDbId: string) =>
      apiClient.germplasmAttributesService.deleteAttributeValue(attributeValueDbId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ['attribute-values', germplasmFilter, attributeFilter] })
      setDeleteTarget(null)
      setDeleteError(null)
      toast.success('Attribute value deleted')
    },
    onError: (err: unknown) => {
      setDeleteError(err instanceof Error ? err.message : 'Failed to delete attribute value.')
    },
  })

  if (germplasmError || attributesError || valuesError) {
    return (
      <div className="p-12 text-center">
        <h3 className="text-lg font-semibold text-red-600 mb-2">Error Loading Data</h3>
        <p className="text-muted-foreground">Please try refreshing the page.</p>
      </div>
    )
  }

  return (
    <div className="space-y-6 animate-fade-in">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl lg:text-3xl font-bold">Attribute Values</h1>
          <p className="text-muted-foreground mt-1">Germplasm characteristic values</p>
        </div>
        <Dialog open={isAddOpen} onOpenChange={(open) => { if (!open) closeDialog(); else openAdd() }}>
          <DialogTrigger asChild>
            <Button onClick={openAdd}>➕ Add Value</Button>
          </DialogTrigger>
          <DialogContent>
            <DialogHeader>
              <DialogTitle>{dialogMode === 'edit' ? 'Edit Attribute Value' : 'Add Attribute Value'}</DialogTitle>
              <DialogDescription>
                {dialogMode === 'edit'
                  ? 'Update the value. Germplasm and attribute identity cannot be changed.'
                  : 'Assign an attribute value to a germplasm'}
              </DialogDescription>
            </DialogHeader>
            <div className="space-y-4 py-4">
              <div className="space-y-2">
                <Label>Germplasm</Label>
                <Select
                  value={newValue.germplasmDbId || undefined}
                  onValueChange={(v) => setNewValue((s) => ({ ...s, germplasmDbId: v }))}
                  disabled={dialogMode === 'edit'}
                >
                  <SelectTrigger>
                    <SelectValue placeholder="Select germplasm..." />
                  </SelectTrigger>
                  <SelectContent>
                    {germplasm.map(g => (
                      <SelectItem key={g.id} value={g.id}>{g.name}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div className="space-y-2">
                <Label>Attribute</Label>
                <Select
                  value={newValue.attributeDbId || undefined}
                  onValueChange={(v) => setNewValue((s) => ({ ...s, attributeDbId: v }))}
                  disabled={dialogMode === 'edit'}
                >
                  <SelectTrigger>
                    <SelectValue placeholder="Select attribute..." />
                  </SelectTrigger>
                  <SelectContent>
                    {attributes.map(a => (
                      <SelectItem key={a.id} value={a.id}>{a.name}</SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>
              <div className="space-y-2">
                <Label>Value</Label>
                <Input
                  placeholder="Enter value..."
                  value={newValue.value}
                  onChange={(e) => setNewValue((s) => ({ ...s, value: e.target.value }))}
                />
              </div>
              <div className="space-y-2">
                <Label>Determined Date</Label>
                <Input
                  type="date"
                  value={newValue.determinedDate}
                  onChange={(e) => setNewValue((s) => ({ ...s, determinedDate: e.target.value }))}
                />
              </div>
            </div>
            {formError && <p className="text-sm text-red-600" role="alert">{formError}</p>}
            <DialogFooter>
              <Button variant="outline" onClick={closeDialog}>Cancel</Button>
              <Button
                onClick={handleAdd}
                disabled={createMutation.isPending || updateMutation.isPending}
              >
                {dialogMode === 'edit'
                  ? (updateMutation.isPending ? 'Saving...' : 'Save Changes')
                  : (createMutation.isPending ? 'Adding...' : 'Add Value')}
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      </div>

      <Card>
        <CardContent className="pt-6">
          <div className="flex flex-col sm:flex-row gap-4">
            <div className="flex-1">
              <Input
                placeholder="Search values..."
                value={search}
                onChange={(e) => setSearch(e.target.value)}
              />
            </div>
            <Select value={germplasmFilter} onValueChange={setGermplasmFilter}>
              <SelectTrigger className="w-[180px]">
                <SelectValue placeholder="Germplasm" />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">All Germplasm</SelectItem>
                {germplasm.map(g => (
                  <SelectItem key={g.id} value={g.id}>{g.name}</SelectItem>
                ))}
              </SelectContent>
            </Select>
            <Select value={attributeFilter} onValueChange={setAttributeFilter}>
              <SelectTrigger className="w-[180px]">
                <SelectValue placeholder="Attribute" />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">All Attributes</SelectItem>
                {attributes.map(a => (
                  <SelectItem key={a.id} value={a.id}>{a.name}</SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        </CardContent>
      </Card>

      <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
        <Card>
          <CardContent className="pt-6">
            <div className="text-2xl font-bold">{values.length}</div>
            <p className="text-sm text-muted-foreground">Total Values</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-6">
            <div className="text-2xl font-bold">{germplasm.length}</div>
            <p className="text-sm text-muted-foreground">Germplasm</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-6">
            <div className="text-2xl font-bold">{attributes.length}</div>
            <p className="text-sm text-muted-foreground">Attributes</p>
          </CardContent>
        </Card>
        <Card>
          <CardContent className="pt-6">
            <div className="text-2xl font-bold">{germplasm.length > 0 ? (values.length / germplasm.length).toFixed(1) : '0'}</div>
            <p className="text-sm text-muted-foreground">Avg per Entry</p>
          </CardContent>
        </Card>
      </div>

      {isLoading ? (
        <Skeleton className="h-64 w-full" />
      ) : (
        <Card>
          <CardHeader>
            <CardTitle>Attribute Values</CardTitle>
            <CardDescription>{values.length} values found</CardDescription>
          </CardHeader>
          <CardContent>
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Germplasm</TableHead>
                  <TableHead>Attribute</TableHead>
                  <TableHead>Value</TableHead>
                  <TableHead>Date</TableHead>
                  <TableHead>Actions</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {values.length === 0 && (
                  <TableRow>
                    <TableCell colSpan={5} className="text-center text-muted-foreground py-8">
                      No attribute values found for the current filters
                    </TableCell>
                  </TableRow>
                )}
                {values.map((av) => (
                  <TableRow key={av.attributeValueDbId}>
                    <TableCell className="font-medium">{av.germplasmName}</TableCell>
                    <TableCell>
                      <Badge variant="outline">{av.attributeName}</Badge>
                    </TableCell>
                    <TableCell>{av.value}</TableCell>
                    <TableCell className="text-sm text-muted-foreground">{av.determinedDate || '-'}</TableCell>
                    <TableCell>
                      <div className="flex gap-1">
                        <Button size="sm" variant="ghost" onClick={() => handleEdit(av)}>Edit</Button>
                        <Button size="sm" variant="ghost" onClick={() => handleDelete(av)}>Delete</Button>
                      </div>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </CardContent>
        </Card>
      )}

      <AlertDialog
        open={deleteTarget !== null}
        onOpenChange={(open) => { if (!open && !deleteMutation.isPending) { setDeleteTarget(null); setDeleteError(null) } }}
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete attribute value?</AlertDialogTitle>
            <AlertDialogDescription>
              This permanently removes the record and cannot be undone.
              {deleteTarget && (
                <span className="mt-2 block font-mono text-xs">
                  Attribute: {deleteTarget.attributeName} · Germplasm: {deleteTarget.germplasmName} · Value: {deleteTarget.value}
                </span>
              )}
            </AlertDialogDescription>
          </AlertDialogHeader>
          {deleteError && <p className="text-sm text-red-600" role="alert">{deleteError}</p>}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={deleteMutation.isPending}>Cancel</AlertDialogCancel>
            <AlertDialogAction
              disabled={deleteMutation.isPending}
              onClick={(e) => {
                e.preventDefault()
                if (deleteTarget && !deleteMutation.isPending) {
                  deleteMutation.mutate(deleteTarget.attributeValueDbId)
                }
              }}
            >
              {deleteMutation.isPending ? 'Deleting...' : 'Delete'}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  )
}
