import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import type { MultiEnvGblupResult } from '../../data/gblup-analysis'

export function MultiEnvGblupResultView({ result }: { result: MultiEnvGblupResult }) {
  return (
    <Card>
      <CardHeader>
        <CardTitle>Multi-environment GBLUP result</CardTitle>
      </CardHeader>
      <CardContent className="space-y-2 text-sm">
        <p>Genomic variance: {result.genomic_variance.toFixed(4)}</p>
        <p>Interaction variance: {result.interaction_variance.toFixed(4)}</p>
        <p>Residual variance: {result.residual_variance.toFixed(4)}</p>
        <p>Restricted log-likelihood: {result.restricted_log_likelihood.toFixed(4)}</p>
        <p>Converged: {String(result.converged)}; boundary: {String(result.boundary)}</p>
        <p>Combined predictions: {result.combined_predictions.length} environments</p>
        <div className="overflow-x-auto">
          <table className="w-full text-xs">
            <thead>
              <tr>
                <th className="text-left">Environment</th>
                {result.genotype_ids.map((id) => (
                  <th key={id} className="text-right">{id}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {result.environment_ids.map((env, ei) => (
                <tr key={env}>
                  <td>{env}</td>
                  {result.genotype_ids.map((_, gi) => (
                    <td key={gi} className="text-right">
                      {result.combined_predictions[ei][gi].toFixed(4)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </CardContent>
    </Card>
  )
}