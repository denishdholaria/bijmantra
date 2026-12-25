import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Link } from 'react-router-dom'
import { apiClient } from '@/lib/api-client'
import { ApiError } from '@/shared/lib/api-errors'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/shared/ui/table'

const pageSize = 20

export function Images() {
  const [page, setPage] = useState(0)
  const discovery = useQuery({
    queryKey: ['brapi', 'supports-image-reads'],
    queryFn: ({ signal }) => apiClient.imagesService.supportsImageReads(signal),
    staleTime: 0,
  })
  const images = useQuery({
    enabled: discovery.isSuccess && discovery.data && !discovery.isFetching,
    queryKey: ['images', page],
    queryFn: () => apiClient.imagesService.getImages(page, pageSize),
    retry: (count, error) => !unavailable(error) && count < 2,
  })
  const items = images.data?.result.data ?? []
  const totalPages = images.data?.metadata.pagination.totalPages ?? 0

  return (
    <section className="space-y-4">
      <h1 className="text-2xl font-bold lg:text-3xl">Images</h1>
      {discovery.isError ? (
        <div role="alert">Could not check image availability. <Button onClick={() => void discovery.refetch()}>Retry</Button></div>
      ) : discovery.isFetching || discovery.isPending || (discovery.data && images.isPending) ? (
        <p role="status">Loading image records…</p>
      ) : !discovery.data || unavailable(images.error) ? (
        <Card><CardContent className="pt-6" role="status">
          Plot image browsing is unavailable on this server.
        </CardContent></Card>
      ) : images.isError ? (
        <div className="space-y-2">
          <p role="alert">{images.error.message}</p>
          <Button type="button" variant="outline" onClick={() => void images.refetch()}>Retry</Button>
        </div>
      ) : images.isSuccess && (
        <>
          <p className="text-muted-foreground">
            To upload or download an image, open its plot in a study’s <strong>Field Measurements</strong> tab.{' '}
            <Link className="text-primary underline" to="/studies">View studies</Link>
          </p>
          {items.length > 0 ? (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Image ID</TableHead>
                  <TableHead>Plot ID</TableHead>
                  <TableHead>Format</TableHead>
                  <TableHead>Dimensions</TableHead>
                  <TableHead>Size</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {items.map(image => (
                  <TableRow key={image.imageDbId}>
                    <TableCell className="font-mono">{image.imageDbId}</TableCell>
                    <TableCell className="font-mono">{image.observationUnitDbId ?? '—'}</TableCell>
                    <TableCell>{image.mimeType ?? '—'}</TableCell>
                    <TableCell>{image.imageWidth && image.imageHeight ? `${image.imageWidth} × ${image.imageHeight} px` : '—'}</TableCell>
                    <TableCell>{image.imageFileSize == null ? '—' : `${image.imageFileSize.toLocaleString()} bytes`}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          ) : <p>No images on this page.</p>}
          {(totalPages > 1 || page > 0) && (
            <nav aria-label="Image pages" className="flex items-center gap-3">
              <Button type="button" variant="outline" disabled={page === 0} onClick={() => setPage(current => current - 1)}>Previous</Button>
              <span>Page {page + 1} of {totalPages}</span>
              <Button type="button" variant="outline" disabled={page + 1 >= totalPages} onClick={() => setPage(current => current + 1)}>Next</Button>
            </nav>
          )}
        </>
      )}
    </section>
  )
}

function unavailable(error: unknown) {
  return error instanceof ApiError && error.statusCode === 501
}
