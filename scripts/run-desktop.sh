#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"

echo "[1/3] Starting svchostd service groups (coresvcs, aisvcs, uisvcs)..."
(cd win_desktop && cargo run --release -p svchostd -- sc query)

echo "[2/3] Booting XenithraOS kernel in QEMU (if qemu-system-x86_64 installed)..."
if command -v qemu-system-x86_64 >/dev/null 2>&1; then
  make iso
  qemu-system-x86_64 -M q35 -m 512M -smp 2 -serial stdio \
    -chardev socket,id=uibridge,path=/tmp/xenithra-ui.sock,server=on,wait=off \
    -serial chardev:uibridge -cdrom build/xenithra-os.iso &
  QEMU_PID=$!
  trap "kill $QEMU_PID 2>/dev/null || true" EXIT
fi

echo "[3/3] Launching Unified Windows-Style DWM GPU Compositor (dwm_compositor)..."
cd win_desktop
cargo run --release -p dwm_compositor
