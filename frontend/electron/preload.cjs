const { contextBridge } = require('electron')

const apiArg = process.argv.find((arg) => arg.startsWith('--desktop-api-url='))

contextBridge.exposeInMainWorld('desktop', {
  platform: process.platform,
  apiUrl: apiArg ? apiArg.slice('--desktop-api-url='.length) : undefined,
})
