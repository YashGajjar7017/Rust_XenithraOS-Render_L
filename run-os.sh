#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

echo "[1/4] Building Rust x86_64 kernel & ISO..."
make iso

QEMU_SOCK="/tmp/xenithra-ui.sock"
rm -f "$QEMU_SOCK"

echo "[2/4] Booting XenithraOS in QEMU (COM1=stdio, COM2=ui_bridge socket)..."
qemu-system-x86_64 -M q35 -m 512M -smp 2 \
  -serial stdio \
  -chardev socket,id=uibridge,path="$QEMU_SOCK",server=on,wait=off \
  -serial chardev:uibridge \
  -device virtio-vga,xres=1280,yres=800 \
  -device i8042 \
  -cdrom build/xenithra-os.iso &
QEMU_PID=$!

echo "[3/4] Starting ui_bridge WebSocket relay on ws://localhost:8765..."
node scripts/bridge_server.mjs &
BRIDGE_PID=$!

trap "kill $QEMU_PID $BRIDGE_PID 2>/dev/null || true" EXIT

cd desktop-prism-ui
if [[ "${1:-}" == "--electron" ]]; then
  echo "[4/4] Starting Vite + Electron Apple Prism Desktop..."
  npm run dev &
  VITE_PID=$!
  trap "kill $QEMU_PID $BRIDGE_PID $VITE_PID 2>/dev/null || true" EXIT
  sleep 2
  npx electron electron/main.cjs
else
  echo "[4/4] Starting Vite Apple Prism Desktop Shell on http://localhost:5173..."
  npm run dev
fi
