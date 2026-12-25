import { useRef, type FormEvent } from 'react'
import { useMutation } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { useAuthStore } from '@/platform/auth/auth'
import { vaultRegistry, vaultScope } from '../../data/vaultRegistry'

interface VaultFormProps {
  scope: string
  onSuccess: (name: string) => void
  onCancel: () => void
}

export function VaultForm({ scope, onSuccess, onCancel }: VaultFormProps) {
  const pending = useRef<{ key: string; id: string } | null>(null)
  const save = useMutation({
    mutationFn: (input: Parameters<typeof vaultRegistry.register>[0]) => {
      if (vaultScope(useAuthStore.getState()) !== scope) throw new Error('The active account or organization changed.')
      return vaultRegistry.register(input)
    },
    onSuccess: saved => onSuccess(saved.name),
  })

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (save.isPending) return
    const fields = new FormData(event.currentTarget)
    const value = (name: string) => String(fields.get(name) ?? '').trim()
    const input = { name: value('name'), location: value('location'), reason: value('reason') }
    const key = JSON.stringify(input)
    if (pending.current?.key !== key) pending.current = { key, id: crypto.randomUUID() }
    save.mutate({ ...input, request_id: pending.current.id })
  }

  return <form aria-label="Register vault" onSubmit={submit} className="space-y-4 rounded-lg border p-4">
    <fieldset disabled={save.isPending} className="grid gap-4 sm:grid-cols-2">
      <div><Label htmlFor="vault-name">Vault name</Label>
        <Input id="vault-name" name="name" required maxLength={128} pattern=".*\S.*" /></div>
      <div><Label htmlFor="vault-location">Storage location</Label>
        <Input id="vault-location" name="location" required maxLength={240} pattern=".*\S.*" /></div>
      <div className="sm:col-span-2"><Label htmlFor="vault-reason">Registration reason</Label>
        <Input id="vault-reason" name="reason" required maxLength={240} pattern=".*\S.*" /></div>
    </fieldset>
    {save.isError && <p role="alert">Vault registration could not be confirmed. {save.error.message}</p>}
    <div className="flex gap-2">
      <Button type="submit" disabled={save.isPending}>{save.isPending ? 'Registering…' : 'Register vault'}</Button>
      <Button type="button" variant="outline" disabled={save.isPending} onClick={onCancel}>Cancel</Button>
    </div>
  </form>
}

export default VaultForm
