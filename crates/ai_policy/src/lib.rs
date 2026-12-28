#![no_std]

//! AI Telemetry & Advisory Policy Layer (`ai_policy`)
//!
//! Strictly decoupled from interrupt handlers and the compositor's per-frame blit loop:
//! - Hot paths only push fixed-size integer samples into a lock-free SPSC ring buffer.
//! - A deferred policy worker (or user-space daemon via `SyscallPolicyAbi`) drains samples,
//!   evaluates bounded heuristics / placeholder quantized weights, and publishes clamped
//!   `PolicyHints`.
//! - If no model is loaded or inference exceeds `MAX_INFERENCE_BUDGET_US`, the agent
//!   immediately falls back to deterministic baseline hints.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use spin::RwLock;

/// Maximum allowed inference time per policy tick (in microseconds) before
/// triggering deterministic fallback mode.
pub const MAX_INFERENCE_BUDGET_US: u32 = 250;

/// Telemetry event categories exported from kernel & compositor hot paths.
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TelemetryEventKind {
    PageFault = 1,
    AllocLatencyNs = 2,
    RunQueueDepth = 3,
    FrameTimeUs = 4,
    SwapPressure = 5,
}

/// Fixed-size telemetry sample. Contains only integer fields (no floating-point).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TelemetrySample {
    pub timestamp_tsc: u64,
    pub value: u64,
    pub aux: u32,
    pub kind: TelemetryEventKind,
    pub cpu_id: u16,
}

impl TelemetrySample {
    pub const fn zeroed() -> Self {
        Self {
            timestamp_tsc: 0,
            value: 0,
            aux: 0,
            kind: TelemetryEventKind::FrameTimeUs,
            cpu_id: 0,
        }
    }
}

/// Lock-free Single-Producer Single-Consumer (SPSC) ring buffer for telemetry.
/// `N` must be a power of two.
pub struct TelemetryRingBuffer<const N: usize> {
    head: AtomicUsize,
    tail: AtomicUsize,
    dropped: AtomicU64,
    slots: UnsafeCell<[TelemetrySample; N]>,
}

// SAFETY: SPSC ring buffer guarantees only one producer writes `head` and one consumer
// writes `tail`, synchronized via Acquire/Release atomic orderings on the indices.
unsafe impl<const N: usize> Sync for TelemetryRingBuffer<N> {}

impl<const N: usize> TelemetryRingBuffer<N> {
    pub const fn new() -> Self {
        assert!(N.is_power_of_two(), "Ring buffer capacity must be power of two");
        Self {
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            dropped: AtomicU64::new(0),
            slots: UnsafeCell::new([TelemetrySample::zeroed(); N]),
        }
    }

    /// Non-blocking push from IRQ or compositor hot path.
    /// Drops the sample and increments `dropped` if the ring is full.
    #[inline]
    pub fn push(&self, sample: TelemetrySample) -> bool {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= N {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let idx = head & (N - 1);
        // SAFETY: `idx` is exclusively owned by the producer until `head` is published.
        unsafe {
            (*self.slots.get())[idx] = sample;
        }
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    /// Non-blocking pop from the deferred policy worker.
    #[inline]
    pub fn pop(&self) -> Option<TelemetrySample> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail == head {
            return None;
        }
        let idx = tail & (N - 1);
        // SAFETY: `idx` is exclusively owned by the consumer until `tail` is updated.
        let sample = unsafe { (*self.slots.get())[idx] };
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        Some(sample)
    }

    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn len(&self) -> usize {
        let head = self.head.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Acquire);
        head.wrapping_sub(tail)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Bounded advisory hints applied by the kernel MM, scheduler, and compositor.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyHints {
    /// Page-cache eviction aggressiveness weight [10..=200], baseline 100.
    pub page_cache_eviction_weight: u8,
    /// Slab allocator low watermark percentage [5..=50], baseline 15.
    pub slab_low_watermark_pct: u8,
    /// Slab allocator high watermark percentage [55..=95], baseline 80.
    pub slab_high_watermark_pct: u8,
    /// Scheduler time-slice bias in ms [-4..=8], baseline 0.
    pub scheduler_slice_bias_ms: i8,
    /// Scheduler CPU affinity stickiness [0..=100], baseline 50.
    pub scheduler_affinity_bias: u8,
    /// Compositor priority boost level [0..=3], baseline 1.
    pub compositor_priority_boost: u8,
    /// When true, the kernel scheduler dedicates maximum CPU slices to the local AI worker.
    pub exclusive_ai_mode: bool,
    /// True when deterministic fallback is active (no model or budget exceeded).
    pub fallback_active: bool,
    /// Last policy evaluation duration in microseconds.
    pub last_inference_us: u32,
    /// Monotonically increasing policy update epoch.
    pub policy_epoch: u64,
}

impl PolicyHints {
    pub const fn deterministic_fallback() -> Self {
        Self {
            page_cache_eviction_weight: 100,
            slab_low_watermark_pct: 15,
            slab_high_watermark_pct: 80,
            scheduler_slice_bias_ms: 0,
            scheduler_affinity_bias: 50,
            compositor_priority_boost: 1,
            exclusive_ai_mode: false,
            fallback_active: true,
            last_inference_us: 0,
            policy_epoch: 0,
        }
    }

    /// Clamps all fields to safe kernel-enforced bounds so a buggy or adversarial
    /// user-space daemon cannot starve memory or lock up scheduling.
    pub fn clamp(mut self) -> Self {
        self.page_cache_eviction_weight = self.page_cache_eviction_weight.clamp(10, 200);
        self.slab_low_watermark_pct = self.slab_low_watermark_pct.clamp(5, 50);
        self.slab_high_watermark_pct = self
            .slab_high_watermark_pct
            .clamp(self.slab_low_watermark_pct.saturating_add(10), 95);
        self.scheduler_slice_bias_ms = self.scheduler_slice_bias_ms.clamp(-4, 8);
        self.scheduler_affinity_bias = self.scheduler_affinity_bias.clamp(0, 100);
        self.compositor_priority_boost = self.compositor_priority_boost.clamp(0, 3);
        self
    }
}

/// Syscall ABI constants for user-space AI policy daemon integration.
pub mod syscall_abi {
    pub const SYS_AI_POLL_TELEMETRY: usize = 0x1001;
    pub const SYS_AI_SUBMIT_HINTS: usize = 0x1002;
    pub const SYS_AI_GET_HINTS: usize = 0x1003;

    #[repr(C)]
    #[derive(Debug, Clone, Copy)]
    pub struct TelemetryBatchHeader {
        pub max_samples: u32,
        pub returned_samples: u32,
        pub dropped_total: u64,
    }
}

/// [PLACEHOLDER: AI Weight Loader]
/// Fixed-point Q8.8 weights for the lightweight linear policy model.
/// In production, these would be loaded from a signed model blob in RAMFS/initrd.
#[derive(Debug, Clone, Copy)]
pub struct PolicyModelWeights {
    pub loaded: bool,
    pub frame_time_gain_q8: i32,
    pub alloc_latency_gain_q8: i32,
    pub page_fault_gain_q8: i32,
    pub run_queue_gain_q8: i32,
}

impl PolicyModelWeights {
    pub const fn unloaded() -> Self {
        Self {
            loaded: false,
            frame_time_gain_q8: 0,
            alloc_latency_gain_q8: 0,
            page_fault_gain_q8: 0,
            run_queue_gain_q8: 0,
        }
    }

    /// Placeholder loader simulating weight deserialization from VFS bytes.
    pub fn load_mock_weights() -> Self {
        Self {
            loaded: true,
            frame_time_gain_q8: 32,
            alloc_latency_gain_q8: 24,
            page_fault_gain_q8: 20,
            run_queue_gain_q8: 16,
        }
    }
}

/// Rolling telemetry summary exposed to the System Monitor / AI Dashboard.
#[derive(Debug, Clone, Copy)]
pub struct TelemetrySummary {
    pub avg_frame_time_us: u64,
    pub p99_frame_time_us: u64,
    pub avg_alloc_latency_ns: u64,
    pub page_faults_per_tick: u64,
    pub avg_run_queue_depth: u64,
    pub total_samples_processed: u64,
    pub dropped_samples: u64,
}

impl TelemetrySummary {
    pub const fn zeroed() -> Self {
        Self {
            avg_frame_time_us: 0,
            p99_frame_time_us: 0,
            avg_alloc_latency_ns: 0,
            page_faults_per_tick: 0,
            avg_run_queue_depth: 0,
            total_samples_processed: 0,
            dropped_samples: 0,
        }
    }
}

/// Supported local quantized AI model profiles configurable from Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiModelProfile {
    BuiltinTiny,
    Local4B,
    Local7B,
    Local8B,
}

impl AiModelProfile {
    pub const fn name(self) -> &'static str {
        match self {
            Self::BuiltinTiny => "Xenithra-Policy-Tiny (Built-in)",
            Self::Local4B => "Llama-3.2-4B-Q4_K_M",
            Self::Local7B => "Qwen-2.5-7B-Q4_K_M",
            Self::Local8B => "Llama-3.1-8B-Q4_K_M",
        }
    }

    pub const fn size_label(self) -> &'static str {
        match self {
            Self::BuiltinTiny => "64 KB (RAM)",
            Self::Local4B => "2.4 GB (Q4_K_M)",
            Self::Local7B => "4.7 GB (Q4_K_M)",
            Self::Local8B => "4.9 GB (Q4_K_M)",
        }
    }

    pub const fn estimated_tps(self) -> u32 {
        match self {
            Self::BuiltinTiny => 1200,
            Self::Local4B => 42,
            Self::Local7B => 26,
            Self::Local8B => 22,
        }
    }
}

/// Lifecycle state for downloading & activating a local 4B-8B model from Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelDownloadState {
    NotDownloaded,
    Downloading { progress_pct: u8 },
    Verifying,
    Active,
}

/// Global configuration for the local AI compute engine, controlled via Settings.
#[derive(Debug, Clone, Copy)]
pub struct AiEngineConfig {
    pub selected_profile: AiModelProfile,
    pub download_state: ModelDownloadState,
    pub exclusive_ai_mode: bool,
    pub tokens_per_sec: u32,
}

impl AiEngineConfig {
    pub const fn new() -> Self {
        Self {
            selected_profile: AiModelProfile::BuiltinTiny,
            download_state: ModelDownloadState::Active,
            exclusive_ai_mode: false,
            tokens_per_sec: 1200,
        }
    }
}

pub static AI_ENGINE_CONFIG: RwLock<AiEngineConfig> = RwLock::new(AiEngineConfig::new());

/// Global telemetry ring buffer (4096 entries) shared between kernel/compositor and policy worker.
pub static TELEMETRY_RING: TelemetryRingBuffer<4096> = TelemetryRingBuffer::new();

/// Active policy hints read by kernel subsystems (MM, scheduler, compositor).
pub static ACTIVE_HINTS: RwLock<PolicyHints> = RwLock::new(PolicyHints::deterministic_fallback());

/// Deferred Mock AI Policy Agent.
/// Runs outside interrupt context and outside the compositor's per-frame blit loop.
pub struct MockPolicyAgent {
    weights: PolicyModelWeights,
    frame_times: [u64; 64],
    frame_idx: usize,
    frame_count: usize,
    summary: TelemetrySummary,
    epoch: u64,
}

impl MockPolicyAgent {
    pub const fn new() -> Self {
        Self {
            weights: PolicyModelWeights::unloaded(),
            frame_times: [0; 64],
            frame_idx: 0,
            frame_count: 0,
            summary: TelemetrySummary::zeroed(),
            epoch: 0,
        }
    }

    pub fn enable_mock_model(&mut self) {
        self.weights = PolicyModelWeights::load_mock_weights();
    }

    pub fn disable_model(&mut self) {
        self.weights = PolicyModelWeights::unloaded();
    }

    pub fn summary(&self) -> TelemetrySummary {
        self.summary
    }

    /// Drains up to `max_batch` samples from `TELEMETRY_RING` and updates `ACTIVE_HINTS`.
    /// `elapsed_us_fn` measures inference duration in microseconds to enforce `MAX_INFERENCE_BUDGET_US`.
    pub fn tick<F: FnOnce() -> u32>(&mut self, max_batch: usize, elapsed_us_fn: F) -> PolicyHints {
        let mut processed = 0usize;
        let mut alloc_sum = 0u64;
        let mut alloc_cnt = 0u64;
        let mut fault_cnt = 0u64;
        let mut rq_sum = 0u64;
        let mut rq_cnt = 0u64;
        let mut frame_sum = 0u64;
        let mut frame_cnt = 0u64;

        while processed < max_batch {
            let Some(sample) = TELEMETRY_RING.pop() else {
                break;
            };
            processed += 1;
            match sample.kind {
                TelemetryEventKind::FrameTimeUs => {
                    self.frame_times[self.frame_idx] = sample.value;
                    self.frame_idx = (self.frame_idx + 1) % self.frame_times.len();
                    if self.frame_count < self.frame_times.len() {
                        self.frame_count += 1;
                    }
                    frame_sum = frame_sum.saturating_add(sample.value);
                    frame_cnt += 1;
                }
                TelemetryEventKind::AllocLatencyNs => {
                    alloc_sum = alloc_sum.saturating_add(sample.value);
                    alloc_cnt += 1;
                }
                TelemetryEventKind::PageFault => {
                    fault_cnt = fault_cnt.saturating_add(1);
                }
                TelemetryEventKind::RunQueueDepth => {
                    rq_sum = rq_sum.saturating_add(sample.value);
                    rq_cnt += 1;
                }
                TelemetryEventKind::SwapPressure => {}
            }
        }

        self.summary.total_samples_processed = self
            .summary
            .total_samples_processed
            .saturating_add(processed as u64);
        self.summary.dropped_samples = TELEMETRY_RING.dropped_count();
        if frame_cnt > 0 {
            self.summary.avg_frame_time_us = frame_sum / frame_cnt;
            self.summary.p99_frame_time_us = self.compute_p99_frame_time();
        }
        if alloc_cnt > 0 {
            self.summary.avg_alloc_latency_ns = alloc_sum / alloc_cnt;
        }
        self.summary.page_faults_per_tick = fault_cnt;
        if rq_cnt > 0 {
            self.summary.avg_run_queue_depth = rq_sum / rq_cnt;
        }

        self.epoch = self.epoch.wrapping_add(1);

        let mut hints = if !self.weights.loaded {
            PolicyHints::deterministic_fallback()
        } else {
            self.evaluate_integer_policy()
        };

        let elapsed_us = elapsed_us_fn();
        if elapsed_us > MAX_INFERENCE_BUDGET_US {
            hints = PolicyHints::deterministic_fallback();
        }
        hints.last_inference_us = elapsed_us;
        hints.policy_epoch = self.epoch;
        let clamped = hints.clamp();

        *ACTIVE_HINTS.write() = clamped;
        clamped
    }

    fn compute_p99_frame_time(&self) -> u64 {
        if self.frame_count == 0 {
            return 0;
        }
        let mut sorted = [0u64; 64];
        sorted[..self.frame_count].copy_from_slice(&self.frame_times[..self.frame_count]);
        // Simple insertion sort over <= 64 elements (no alloc needed).
        for i in 1..self.frame_count {
            let key = sorted[i];
            let mut j = i;
            while j > 0 && sorted[j - 1] > key {
                sorted[j] = sorted[j - 1];
                j -= 1;
            }
            sorted[j] = key;
        }
        let idx = ((self.frame_count * 99) / 100).min(self.frame_count - 1);
        sorted[idx]
    }

    fn evaluate_integer_policy(&self) -> PolicyHints {
        let mut hints = PolicyHints::deterministic_fallback();
        hints.fallback_active = false;
        let cfg = *AI_ENGINE_CONFIG.read();
        hints.exclusive_ai_mode = cfg.exclusive_ai_mode
            && matches!(cfg.download_state, ModelDownloadState::Active);

        // If p99 frame time > 16.6ms (60Hz budget), boost compositor priority and shorten slice bias.
        if self.summary.p99_frame_time_us > 16_667 {
            hints.compositor_priority_boost = 3;
            hints.scheduler_slice_bias_ms = -2;
        } else if self.summary.p99_frame_time_us > 10_000 {
            hints.compositor_priority_boost = 2;
        } else {
            hints.compositor_priority_boost = 1;
        }

        // If page faults or allocation latency spike, increase eviction weight & adjust slab watermarks.
        if self.summary.page_faults_per_tick > 32 || self.summary.avg_alloc_latency_ns > 5_000 {
            hints.page_cache_eviction_weight = 145;
            hints.slab_low_watermark_pct = 10;
            hints.slab_high_watermark_pct = 70;
        }

        // If run queue is deep, increase CPU affinity stickiness to reduce cache thrashing.
        if self.summary.avg_run_queue_depth > 4 {
            hints.scheduler_affinity_bias = 80;
            hints.scheduler_slice_bias_ms = hints.scheduler_slice_bias_ms.saturating_add(2);
        }

        hints
    }
}
