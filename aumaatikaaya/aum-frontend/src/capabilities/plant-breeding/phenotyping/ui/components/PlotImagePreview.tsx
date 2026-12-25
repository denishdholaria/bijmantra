import { useCallback, useEffect, useRef, useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from '@/components/ui/dialog'
import { plotImages, type PlotImageMetadata } from '../../data/plotImages'

export function PlotImagePreview({ image }: { image: PlotImageMetadata }) {
  const [open, setOpen] = useState(false)
  const request = useRef<AbortController | null>(null)
  const preview = useMutation({
    mutationFn: (signal: AbortSignal) => plotImages.content(image, signal),
    retry: false,
    gcTime: 0,
  })

  useEffect(() => () => request.current?.abort(), [])

  function load() {
    const controller = new AbortController()
    request.current = controller
    preview.mutate(controller.signal)
  }

  function changeOpen(next: boolean) {
    setOpen(next)
    if (next) {
      load()
    } else {
      request.current?.abort()
      request.current = null
      preview.reset()
    }
  }

  return <Dialog open={open} onOpenChange={changeOpen}>
    <DialogTrigger asChild>
      <Button type="button" variant="outline">Preview image</Button>
    </DialogTrigger>
    <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
      <DialogHeader>
        <DialogTitle>Plot image preview</DialogTitle>
        <DialogDescription>{image.capture_source} · {image.width} × {image.height} px</DialogDescription>
      </DialogHeader>
      {open && preview.isPending && <p role="status">Loading image…</p>}
      {open && preview.isError && <div className="space-y-2">
        <p role="alert" className="text-sm text-destructive">{preview.error.message}</p>
        <Button type="button" variant="outline" onClick={load}>Retry preview</Button>
      </div>}
      {open && preview.data && <PreviewImage blob={preview.data} description={image.capture_source} />}
    </DialogContent>
  </Dialog>
}

function PreviewImage({ blob, description }: { blob: Blob; description: string }) {
  const attach = useCallback((element: HTMLImageElement | null) => {
    if (!element) return
    const url = URL.createObjectURL(blob)
    element.src = url
    return () => URL.revokeObjectURL(url)
  }, [blob])

  return <img ref={attach} alt={description} className="mx-auto max-h-[65vh] max-w-full object-contain" />
}
