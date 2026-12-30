# XenithraOS Architecture & How Windows Works

## 1. How Windows (NT) Works vs. XenithraOS

| Layer | Microsoft Windows (NT) | XenithraOS |
|---|---|---|
| **Bootloader** | `bootmgfw.efi` -> `winload.efi` | Limine v8 (BIOS + UEFI) -> `kernel.elf` |
| **Kernel** | `ntoskrnl.exe` (MM, Scheduler, I/O Mgr, Object Mgr) | `crates/kernel` (`no_std` x86_64: GDT/IDT, 4-level paging, 32 MiB Heap, Scheduler) |
| **Service Manager** | `services.exe` (SCM) | `crates/svcmgr` (`iod`, `devd`, `netd`, `vfsd`, `ai_policyd`, `compositor`, `shell_srv`, `electrond`) |
| **Display / Desktop** | `dwm.exe` (DirectX composition) + `explorer.exe` | Dual-mode: (1) Native `compositor` + `desktop_shell` on GOP/VMSVGA framebuffer; (2) `desktop-prism-ui` (Electron + Vite + React 19) over `ui_bridge` (`COM2`) |
| **Executable Format** | PE32+ (`.exe` / `.dll`) via `ntdll.dll` + `kernel32.dll` + `user32.dll` | Native kernel services + `WinExecApp` PE32+ sandbox inspector (`/Programs/*.exe`) |
| **Package Manager** | `winget` / MSIX | `VulenRT` (`desktop_shell/src/pkg_manager.rs`) |

## 2. Boot & I/O Service Initialization Order (`svcmgr`)
1. `iod` -> Initializes PS/2 (`i8042`), `COM1` debug serial, and `COM2` (`0x2F8`) `ui_bridge` UART.
2. `devd` -> Normalizes keyboard/mouse events.
3. `netd` -> VirtIO-Net / loopback IPC stub.
4. `vfsd` -> Seeds `/Desktop`, `/Documents`, `/Programs`, `/System` in RAMFS.
5. `ai_policyd` -> Consumes `TELEMETRY_RING` outside IRQs and publishes bounded `PolicyHints`.
6. `compositor` + `shell_srv` -> Renders Blue Boot Splash -> Glass Lock Screen -> Apple Prism Desktop.
7. `electrond` -> Supervises `ui_bridge` JSON-RPC channel for the Electron + Vite frontend.
