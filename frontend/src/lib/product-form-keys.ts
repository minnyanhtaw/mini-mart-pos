export function isProductFormBarcodeField(target: EventTarget | null): boolean {
  return typeof HTMLInputElement !== 'undefined'
    && target instanceof HTMLInputElement
    && target.dataset.barcodeField === 'true'
}
