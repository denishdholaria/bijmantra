import { CommercialInventoryNotice } from '../components/CommercialInventoryNotice'

export function Warehouse() {
  return (
    <div className="mx-auto max-w-5xl space-y-6 p-4 sm:p-6">
      <h1 className="text-2xl font-semibold">Warehouse</h1>
      <CommercialInventoryNotice view="warehouse" />
    </div>
  )
}

export default Warehouse
