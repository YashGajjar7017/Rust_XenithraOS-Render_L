//! Rendering Backend Abstraction:
//! - `SoftwarePremulBackend`: High-quality premultiplied ARGB + damage-rect software pipeline.
//! - `VirtioGpu3dStub`: [STUB: VirtIO-GPU 3D/VirGL] command-queue descriptor stub.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    SoftwarePremul,
    VirtioGpu3d,
}

pub trait RenderBackend: Send {
    fn kind(&self) -> BackendKind;
    fn name(&self) -> &'static str;
    fn supports_hardware_blur(&self) -> bool;
}

pub struct SoftwarePremulBackend;

impl RenderBackend for SoftwarePremulBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::SoftwarePremul
    }

    fn name(&self) -> &'static str {
        "Software Premultiplied ARGB + Dual-Kawase"
    }

    fn supports_hardware_blur(&self) -> bool {
        false
    }
}

/// [STUB: VirtIO-GPU 3D / VirGL]
/// Placeholder for PCI VirtIO-GPU (vendor 0x1AF4, device 0x1050) 3D VirGL context &
/// shader-backed offscreen render targets. Falls back to `SoftwarePremulBackend` when
/// no VirGL capset is negotiated.
pub struct VirtioGpu3dStub {
    pub detected: bool,
}

impl VirtioGpu3dStub {
    pub const fn probe_stub() -> Self {
        Self { detected: false }
    }
}

impl RenderBackend for VirtioGpu3dStub {
    fn kind(&self) -> BackendKind {
        BackendKind::VirtioGpu3d
    }

    fn name(&self) -> &'static str {
        "VirtIO-GPU 3D VirGL (Stub -> Software Fallback)"
    }

    fn supports_hardware_blur(&self) -> bool {
        self.detected
    }
}
