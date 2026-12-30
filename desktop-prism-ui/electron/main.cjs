const { app, BrowserWindow } = require('electron');
const path = require('node:path');

function createPrismDesktop() {
  const win = new BrowserWindow({
    width: 1280,
    height: 800,
    frame: false,
    transparent: false,
    backgroundColor: '#050a18',
    title: 'XenithraOS Prism Desktop',
    webPreferences: {
      nodeIntegration: false,
      contextIsolation: true,
    },
  });

  const devUrl = process.env.VITE_DEV_URL || 'http://localhost:5173';
  if (process.env.USE_DIST === '1') {
    win.loadFile(path.join(__dirname, '..', 'dist', 'index.html'));
  } else {
    win.loadURL(devUrl);
  }
}

app.whenReady().then(() => {
  createPrismDesktop();
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createPrismDesktop();
  });
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
