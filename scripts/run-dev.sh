#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"

echo "[1/4] Building Rust x86_64 kernel ISO..."
make iso

QEMU_SOCK="/tmp/xenithra-ui.sock"
rm -f "$QEMU_SOCK"

echo "[2/4] Booting XenithraOS kernel in QEMU (COM2 -> $QEMU_SOCK)..."
qemu-system-x86_64 -M q35 -m 512M -smp 2 \
  -serial stdio \
  -chardev socket,id=uibridge,path="$QEMU_SOCK",server=on,wait=off \
  -serial chardev:uibridge \
  -device virtio-vga,xres=1280,yres=800 \
  -device i8042 \
  -cdrom build/xenithra-os.iso &
QEMU_PID=$!

echo "[3/4] Starting ipc_bridge relay + web-islands dev server..."
node scripts/bridge_server.mjs &
BRIDGE_PID=$!
(cd web-islands && npm run dev) &
WEB_PID=$!

trap "kill $QEMU_PID $BRIDGE_PID $WEB_PID 2>/dev/null || true" EXIT

echo "[4/4] Launching Native wgpu Compositor & Shell (shell-native)..."
cd shell-native
cargo run --release
