use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::arch::global_asm;
use spin::Mutex;

use ai_policy::{TelemetryEventKind, TelemetrySample, ACTIVE_HINTS, TELEMETRY_RING};

use crate::serial::rdtsc;

// Minimal x86_64 callee-saved context switch stub.
// Signature: extern "C" fn context_switch(old_rsp: *mut u64, new_rsp: u64)
global_asm!(
    ".global context_switch",
    "context_switch:",
    "push rbx",
    "push rbp",
    "push r12",
    "push r13",
    "push r14",
    "push r15",
    "pushfq",
    "mov [rdi], rsp",
    "mov rsp, rsi",
    "popfq",
    "pop r15",
    "pop r14",
    "pop r13",
    "pop r12",
    "pop rbp",
    "pop rbx",
    "ret",
);

extern "C" {
    pub fn context_switch(old_rsp: *mut u64, new_rsp: u64);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadState {
    Ready,
    Running,
    Blocked,
}

pub struct Thread {
    pub id: usize,
    pub name: &'static str,
    pub rsp: u64,
    pub state: ThreadState,
    pub is_compositor: bool,
    _stack: Box<[u8]>,
}

pub struct Scheduler {
    threads: Vec<Thread>,
    current: usize,
}

impl Scheduler {
    const fn new() -> Self {
        Self {
            threads: Vec::new(),
            current: 0,
        }
    }

    pub fn init_boot_thread(&mut self) {
        self.threads.push(Thread {
            id: 0,
            name: "compositor_main",
            rsp: 0,
            state: ThreadState::Running,
            is_compositor: true,
            _stack: vec![0u8; 0].into_boxed_slice(),
        });
    }

    pub fn spawn(&mut self, name: &'static str, entry: extern "C" fn() -> !) -> usize {
        let id = self.threads.len();
        let stack_size = 16 * 1024;
        let mut stack = vec![0u8; stack_size].into_boxed_slice();
        let stack_top = stack.as_mut_ptr() as u64 + stack_size as u64;

        // Prepare initial stack frame matching `context_switch` pop order:
        // [ret_addr (entry), rbx, rbp, r12, r13, r14, r15, rflags(0x202)]
        let mut sp = stack_top;
        // SAFETY: Writing initial 8-byte words inside the newly allocated 16 KiB stack.
        unsafe {
            sp -= 8;
            *(sp as *mut u64) = entry as usize as u64;
            for _ in 0..6 {
                sp -= 8;
                *(sp as *mut u64) = 0;
            }
            sp -= 8;
            *(sp as *mut u64) = 0x202; // IF=1
        }

        self.threads.push(Thread {
            id,
            name,
            rsp: sp,
            state: ThreadState::Ready,
            is_compositor: false,
            _stack: stack,
        });
        id
    }

    /// Prepares a cooperative context switch and returns `(old_rsp_ptr, new_rsp)`
    /// so `SCHEDULER` lock can be dropped BEFORE calling `context_switch`.
    pub fn prepare_switch(&mut self) -> Option<(*mut u64, u64)> {
        if self.threads.len() <= 1 {
            return None;
        }
        let ready_count = self
            .threads
            .iter()
            .filter(|t| t.state == ThreadState::Ready)
            .count();
        TELEMETRY_RING.push(TelemetrySample {
            timestamp_tsc: rdtsc(),
            value: ready_count as u64,
            aux: 0,
            kind: TelemetryEventKind::RunQueueDepth,
            cpu_id: 0,
        });

        let hints = *ACTIVE_HINTS.read();
        let prev = self.current;
        let next = (prev + 1) % self.threads.len();
        if next == prev || self.threads[next].state == ThreadState::Blocked {
            return None;
        }
        if hints.exclusive_ai_mode && self.threads[prev].name == "ai_policy_worker" && ready_count == 0 {
            return None;
        }
        if self.threads[prev].is_compositor && !hints.exclusive_ai_mode && hints.compositor_priority_boost >= 3 && ready_count == 0 {
            return None;
        }

        self.threads[prev].state = ThreadState::Ready;
        self.threads[next].state = ThreadState::Running;
        self.current = next;

        let old_rsp_ptr = &mut self.threads[prev].rsp as *mut u64;
        let new_rsp = self.threads[next].rsp;
        Some((old_rsp_ptr, new_rsp))
    }
}

pub static SCHEDULER: Mutex<Scheduler> = Mutex::new(Scheduler::new());

pub fn init() {
    SCHEDULER.lock().init_boot_thread();
}

/// Yields the current thread without holding `SCHEDULER` across `context_switch`.
pub fn yield_now() {
    let switch_info = SCHEDULER.lock().prepare_switch();
    if let Some((old_rsp_ptr, new_rsp)) = switch_info {
        // SAFETY: `SCHEDULER` lock is released; both `old_rsp_ptr` and `new_rsp` are valid stacks.
        unsafe {
            context_switch(old_rsp_ptr, new_rsp);
        }
    }
}
