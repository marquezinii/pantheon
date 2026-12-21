"use strict";

const { ipcRenderer } = require("electron");

ipcRenderer.on("pantheon:connection-loading", (_event, label) => {
  const status = document.getElementById("status");
  if (status && typeof label === "string") status.textContent = label;
});
