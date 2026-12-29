// Shared Typed IPC Contract between Rust Kernel `ui_bridge` and `desktop-prism-ui`.

export const CAP_VFS = 1 << 0;
export const CAP_PROC = 1 << 1;
export const CAP_TERM = 1 << 2;
export const CAP_AI = 1 << 3;
export const CAP_SVC = 1 << 4;
export const CAP_ALL = CAP_VFS | CAP_PROC | CAP_TERM | CAP_AI | CAP_SVC;

export interface ProcessInfo {
  pid: number;
  name: string;
  state: 'Running' | 'Ready' | 'Sleeping' | 'Exited';
  rss_kb: number;
  cpu_pct: number;
  threads: number;
  priority_boost: number;
  caps: number;
}

export interface DirEntryInfo {
  name: string;
  is_dir: boolean;
  size: number;
}

export interface ServiceStatus {
  name: string;
  state: 'Ready' | 'Starting' | 'Failed' | 'Stopped';
  restarts: number;
}

export interface AiPolicyStatus {
  exclusive_ai_mode: boolean;
  fallback_active: boolean;
  model_name: string;
  tokens_per_sec: number;
  epoch: number;
  inference_us: number;
  eviction_weight: number;
  slab_low_pct: number;
  slab_high_pct: number;
  slice_bias_ms: number;
  compositor_boost: number;
  ring_pending: number;
  ring_dropped: number;
}

export type IpcMethod =
  | 'ping'
  | 'procd.list'
  | 'procd.spawn'
  | 'procd.kill'
  | 'procd.set_priority'
  | 'vfsd.list_dir'
  | 'vfsd.read_file'
  | 'vfsd.write_file'
  | 'vfsd.mkdir'
  | 'vfsd.rename'
  | 'vfsd.delete'
  | 'termd.exec'
  | 'ai_policyd.status'
  | 'ai_policyd.set_mode'
  | 'svcmgr.list'
  | 'svcmgr.action';

export interface IpcRequestEnvelope {
  id: number;
  method: IpcMethod;
  caps: number;
  params?: Record<string, unknown>;
}

export interface IpcResponseEnvelope<T = unknown> {
  id: number;
  ok: boolean;
  result?: T;
  error?: string;
}

export type KernelEvent =
  | { type: 'TelemetryTick'; data: { uptime_s: number; mem_used_kb: number; mem_total_kb: number; frame_us: number; ai: AiPolicyStatus } }
  | { type: 'ServiceStateChanged'; data: ServiceStatus }
  | { type: 'FsEvent'; data: { op: string; path: string } }
  | { type: 'PtyOutput'; data: { text: string } }
  | { type: 'ProcessExited'; data: { pid: number } };
