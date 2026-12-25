import type { GblupResult } from '../../data/gblup-analysis'

export interface GblupResultViewProps {
  result: GblupResult
}

export function GblupResultView({ result }: GblupResultViewProps) {
  return (
    <section aria-label="GBLUP prediction and reliability results">
      <table>
        <caption>GBLUP breeding values, PEV, reliability, and accuracy</caption>
        <thead>
          <tr>
            <th scope="col">Genotype</th>
            <th scope="col">Breeding value</th>
            <th scope="col">PEV</th>
            <th scope="col">Reliability</th>
            <th scope="col">Accuracy</th>
          </tr>
        </thead>
        <tbody>
          {result.genotype_ids.map((genotypeId, index) => (
            <tr key={genotypeId}>
              <th scope="row">{genotypeId}</th>
              <td>{result.breeding_values[index]?.toFixed(6)}</td>
              <td>{result.pev[index]?.toFixed(6)}</td>
              <td>{result.reliability[index]?.toFixed(6)}</td>
              <td>{result.accuracy[index]?.toFixed(6)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  )
}

export default GblupResultView
