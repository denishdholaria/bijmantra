// Exercise the published BrAPI.js browser bundle against the disposable fixture only.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

const bundle = readFileSync(process.argv[2])
assert.equal(
  createHash('sha256').update(bundle).digest('hex'),
  '9409a95248e6f0bc9e72e87aaaa90927a657160ddf9a8fee41f8f55dfc948edd',
  'Expected @solgenomics/brapijs 2.0.3 build/BrAPI.js',
)
const { base, token, key, payload, balances } = JSON.parse(readFileSync(0, 'utf8'))
assert.match(base, /^http:\/\/127\.0\.0\.1:[0-9]+$/)
const reads = []
const unit = payload[0].units
const grams = unit === 'g'
const wireRows = grams ? payload.map(row => ({ ...row, amount: JSON.rawJSON(row.amount) })) : payload

// Keep numeric grammar on the wire. Capture gram tokens before Number rounding.
// Reject quoted numeric responses even when their text looks correct.
function parseAmounts(text) {
  return JSON.parse(text, (name, value, context) => {
    if (name !== 'amount' || !grams) return value
    assert.equal(typeof value, 'number')
    return context.source
  })
}

// The library prints its own auth parameter and lacks custom header options.
// Supply both headers at the transport boundary and never follow a redirect.
async function fixtureFetch(url, options) {
  const target = new URL(url)
  assert.equal(target.origin, base)
  assert.ok(target.pathname.startsWith('/brapi/v2/seedlots'))
  const headers = new Headers(options.headers)
  headers.set('Authorization', 'Bearer ' + token)
  if (options.method === 'post') {
    assert.equal(target.pathname, '/brapi/v2/seedlots/transactions')
    assert.deepEqual(parseAmounts(options.body), payload)
    headers.set('Idempotency-Key', key)
  } else {
    assert.equal(options.method, 'get')
  }
  const response = await fetch(target, { ...options, headers, redirect: 'error' })
  assert.equal(response.status, 200, options.method + ' ' + target.pathname)
  if (options.method === 'get') reads.push(response.headers.get('X-Seed-Lot-Read-Id'))
  if (grams) return { json: async () => parseAmounts(await response.text()) }
  return response
}

const { BrAPI } = runInNewContext(bundle.toString() + '\n;({ BrAPI })', {
  window: { fetch: fixtureFetch },
})
const client = BrAPI(base + '/brapi/v2', 'v2.1')
const collect = node => new Promise(resolve => node.all(resolve))

// BrAPI.js copies parameters into a plain object. Keep the required JSON array.
// Map mode keeps the same result.data shape for paginated GET and unpaged POST.
const [{ data: rows }] = await collect(client.seedlots_transactions_store({ toJSON: () => wireRows }, 'map'))
const ids = entries => Array.from(entries, row => row.transactionDbId).sort()
assert.equal(rows.length, 2)
assert.equal(new Set(ids(rows)).size, 2)
const { fromSeedLotDbId, toSeedLotDbId } = payload[0]
const amounts = new Map(rows.map(row => [row.transactionDbId, row.amount]))
function checkTransfers(entries) {
  assert.deepEqual(ids(entries), ids(rows))
  for (const entry of entries) {
    assert.equal(entry.units, unit)
    assert.equal(entry.amount, amounts.get(entry.transactionDbId))
  }
}
for (const [seedLotDbId, transactionDirection, expected] of [
  [fromSeedLotDbId, 'FROM', balances[0]],
  [toSeedLotDbId, 'TO', balances[1]],
]) {
  const [detail] = await collect(client.seedlots_detail({ seedLotDbId }))
  assert.equal(detail.seedLotDbId, seedLotDbId)
  assert.equal(detail.amount, grams ? expected : Number(expected))
  assert.equal(detail.units, unit)
  const [history] = await collect(client.seedlots_detail_transactions({ seedLotDbId, transactionDirection }))
  checkTransfers(history.data)
}
const [{ data: transactions }] = await collect(client.seedlots_transactions({ seedLotDbId: toSeedLotDbId }, 'map'))
checkTransfers(transactions)
// BrAPI.js attaches a circular __response to the result.
const receipts = rows.map(({ transactionDbId, transactionTimestamp, amount }) =>
  ({ transactionDbId, transactionTimestamp, amount }))
process.stdout.write(JSON.stringify({ receipts, reads }))
