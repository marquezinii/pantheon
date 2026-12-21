"use strict";

const { contextBridge, ipcRenderer } = require("electron");

contextBridge.exposeInMainWorld("pantheonBrowserPermission", {
  getInfo: () => ipcRenderer.invoke("pantheon:browser-permission-info"),
  choose: (choice) => ipcRenderer.invoke("pantheon:browser-permission-choose", choice),
});
