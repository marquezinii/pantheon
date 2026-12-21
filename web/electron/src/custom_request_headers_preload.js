// Narrow bridge for the bundled Custom Request Headers window.

"use strict";

const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld(
  "pantheonCustomRequestHeaders",
  Object.freeze({
    /** Resolves with the saved `[{ name, value }]` list. */
    get: () => ipcRenderer.invoke("pantheon:custom-request-headers-get"),
    /** Resolves with `{ ok: true, headers }` or `{ ok: false, error }`. */
    save: (headers) => ipcRenderer.invoke("pantheon:custom-request-headers-save", headers),
    close: () => ipcRenderer.send("pantheon:custom-request-headers-close"),
  }),
);
