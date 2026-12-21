// Narrow bridge for the bundled About window.

"use strict";

const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld(
  "pantheonAbout",
  Object.freeze({
    getInfo: () => ipcRenderer.invoke("pantheon:about-get-info"),
    getDesktopUpdateStatus: () => ipcRenderer.invoke("pantheon:about-get-desktop-update-status"),
    checkDesktopUpdates: () => ipcRenderer.invoke("pantheon:about-check-desktop"),
    downloadDesktopUpdate: () => ipcRenderer.invoke("pantheon:about-download-desktop-update"),
    installDesktopUpdate: () => ipcRenderer.invoke("pantheon:about-install-desktop-update"),
    onDesktopUpdateStatus: (callback) => {
      const listener = (_event, status) => callback(status);
      ipcRenderer.on("pantheon:update-status", listener);
      return () => ipcRenderer.removeListener("pantheon:update-status", listener);
    },
    close: () => ipcRenderer.send("pantheon:about-close"),
  }),
);
