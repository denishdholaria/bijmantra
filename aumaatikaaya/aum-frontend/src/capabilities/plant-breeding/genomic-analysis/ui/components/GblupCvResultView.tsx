import type { GblupCvResult } from '../../data/gblup-analysis'

export interface GblupCvResultViewProps {
  result: GblupCvResult
}

export function GblupCvResultView({ result }: GblupCvResultViewProps) {
  return (
    <section aria-label="GBLUP CV1 cross-validation results">
      <h2>Empirical predictive ability</h2>
      <p>
        Mean predictive ability: {result.aggregate.mean_predictive_ability?.toFixed(6) ?? 'non-estimable'}
        {' '} (SD {result.aggregate.std_predictive_ability?.toFixed(6) ?? 'non-estimable'})
      </p>
      <p>Mean calibration slope: {result.aggregate.mean_calibration_slope?.toFixed(6) ?? 'non-estimable'}</p>
      <p>Mean bias: {result.aggregate.mean_bias?.toFixed(6) ?? 'non-estimable'}</p>
      <p>Mean RMSE: {result.aggregate.mean_rmse?.toFixed(6) ?? 'non-estimable'}</p>
      <p>Mean MAE: {result.aggregate.mean_mae?.toFixed(6) ?? 'non-estimable'}</p>
      <p>Successful folds: {result.aggregate.successful_folds}; failed folds: {result.aggregate.failed_folds}</p>
      <p>Evaluated genotypes: {result.aggregate.evaluated_genotypes}</p>

      {result.repetitions.map((repetition) => (
        <div key={repetition.repetition}>
          <h3>Repetition {repetition.repetition + 1}</h3>
          {repetition.folds.map((fold) => (
            <div key={`${repetition.repetition}-${fold.fold}`}>
              <h4>Fold {fold.fold + 1} — {fold.status}</h4>
              {fold.error && <p role="alert">{fold.error}</p>}
              {fold.predictions.length > 0 && (
                <table>
                  <caption>Fold {fold.fold + 1} predicted and adjusted observed values</caption>
                  <thead>
                    <tr>
                      <th scope="col">Genotype</th>
                      <th scope="col">Predicted breeding value</th>
                      <th scope="col">Adjusted phenotype</th>
                      <th scope="col">PEV</th>
                      <th scope="col">Reliability</th>
                    </tr>
                  </thead>
                  <tbody>
                    {fold.predictions.map((prediction) => (
                      <tr key={prediction.genotype_id}>
                        <th scope="row">{prediction.genotype_id}</th>
                        <td>{prediction.predicted_breeding_value.toFixed(6)}</td>
                        <td>{prediction.adjusted_phenotype.toFixed(6)}</td>
                        <td>{prediction.pev.toFixed(6)}</td>
                        <td>{prediction.reliability.toFixed(6)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </div>
          ))}
        </div>
      ))}
    </section>
  )
}

export default GblupCvResultView