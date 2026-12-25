import { useMutation, useQueryClient } from '@tanstack/react-query'
import { Link, useNavigate } from 'react-router-dom'
import { Alert, AlertDescription } from '@/shared/ui/alert'
import { Button } from '@/shared/ui/button'
import { Input } from '@/shared/ui/input'
import { Label } from '@/shared/ui/label'
import { accessionCatalog, accessionCatalogKey } from '../../data/accessionCatalog'
import { useAuthStore } from '@/platform/auth/auth'
import { accessionScope, canWriteAccessions } from '../../hooks/useAccessionRead'

export function AccessionNew() {
  const canWrite = useAuthStore(canWriteAccessions)
  const scope = useAuthStore(accessionScope)
  if (!canWrite) return <p role="alert">Accession write permission is required to register an accession.</p>
  return <Registration key={scope} scope={scope} />
}

function Registration({ scope }: { scope: string }) {
  const navigate = useNavigate()
  const queryClient = useQueryClient()
  const registration = useMutation({
    mutationFn: ({ number, name }: { number: string; name: string }) => accessionCatalog.register(number, name),
    onSuccess: async (accession) => {
      await queryClient.invalidateQueries({ queryKey: accessionCatalogKey })
      if (accessionScope(useAuthStore.getState()) === scope) navigate(`/seed-bank/accessions/${accession.id}`)
    },
  })

  return (
    <section className="max-w-xl space-y-5">
      <Link className="text-primary underline" to="/seed-bank/accessions">Back to Accessions</Link>
      <h1 className="text-2xl font-semibold">Register accession</h1>
      <form className="space-y-4" onSubmit={(event) => {
        event.preventDefault()
        const fields = new FormData(event.currentTarget)
        registration.mutate({
          number: String(fields.get('number') ?? '').trim(),
          name: String(fields.get('name') ?? '').trim(),
        })
      }}>
        <div className="space-y-2">
          <Label htmlFor="accession-number">Accession number</Label>
          <Input id="accession-number" name="number" maxLength={128} required disabled={registration.isPending} />
        </div>
        <div className="space-y-2">
          <Label htmlFor="accession-name">Name (optional)</Label>
          <Input id="accession-name" name="name" maxLength={256} disabled={registration.isPending} />
        </div>
        {registration.isError && <Alert variant="destructive"><AlertDescription>{registration.error.message}</AlertDescription></Alert>}
        <Button type="submit" disabled={registration.isPending}>{registration.isPending ? 'Registering…' : 'Register accession'}</Button>
      </form>
    </section>
  )
}

export default AccessionNew
