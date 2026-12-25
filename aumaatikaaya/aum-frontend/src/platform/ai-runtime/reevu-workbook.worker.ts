import { previewWorkbook } from './reevu-workbook'

self.onmessage = ({ data }) => {
  try {
    self.postMessage(previewWorkbook(data.bytes, data.limit))
  } catch {
    self.postMessage(null)
  }
}
