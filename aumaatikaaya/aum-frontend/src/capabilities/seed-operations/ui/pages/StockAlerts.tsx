import { CommercialInventoryNotice } from '../components/CommercialInventoryNotice'

export function StockAlerts() {
  return (
    <div className="mx-auto max-w-5xl space-y-6 p-4 sm:p-6">
      <h1 className="text-2xl font-semibold">Stock Alerts</h1>
      <CommercialInventoryNotice view="alerts" />
    </div>
  )
}

export default StockAlerts
