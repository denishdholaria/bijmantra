import { useQuery } from '@tanstack/react-query'
import { Link, useParams } from 'react-router-dom'
import { trialService } from '@/capabilities/plant-breeding/trials'
import { TrialCreationForm } from '@/capabilities/plant-breeding/trials/ui'
import { Button } from '@/components/ui/button'

export function TrialEdit() {
  const { trialDbId = '' } = useParams()
  const trial = useQuery({
    queryKey: ['trial', trialDbId],
    queryFn: () => trialService.getTrial(trialDbId),
    enabled: !!trialDbId,
  })
  if (trial.isPending) return <p role="status">Loading trial…</p>
  if (trial.isError || !trial.data) {
    return <div className="space-y-3">
      <p role="alert">Unable to load this trial.</p>
      <Button asChild variant="outline"><Link to="/trials">Back to Trials</Link></Button>
    </div>
  }
  return <TrialCreationForm key={trialDbId} trial={trial.data} />
}
