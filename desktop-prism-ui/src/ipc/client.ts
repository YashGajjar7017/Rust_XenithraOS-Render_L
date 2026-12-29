import {
  CAP_ALL,
  type IpcMethod,
  type IpcRequestEnvelope,
  type IpcResponseEnvelope,
} from '../../../protocol/ts/ipc';

type PendingCall = {
  resolve: (val: unknown) => void;
  reject: (err: Error) => void;
};

class KernelIpcClient {
  private ws: WebSocket | null = null;
  private nextId = 1;
  private pending = new Map<number, PendingCall>();
  private listeners = new Set<(connected: boolean) => void>();
  public connected = false;

  connect(url = 'ws://localhost:8765') {
    if (this.ws && (this.ws.readyState === WebSocket.OPEN || this.ws.readyState === WebSocket.CONNECTING)) {
      return;
    }
    const ws = new WebSocket(url);
    this.ws = ws;

    ws.onopen = () => {
      this.connected = true;
      this.listeners.forEach((cb) => cb(true));
    };

    ws.onclose = () => {
      this.connected = false;
      this.listeners.forEach((cb) => cb(false));
      setTimeout(() => this.connect(url), 1500);
    };

    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(String(ev.data)) as IpcResponseEnvelope;
        const p = this.pending.get(msg.id);
        if (p) {
          this.pending.delete(msg.id);
          if (msg.ok) {
            p.resolve(msg.result);
          } else {
            p.reject(new Error(msg.error ?? 'IPC error'));
          }
        }
      } catch {
        // Ignore malformed frame
      }
    };
  }

  onStatusChange(cb: (connected: boolean) => void): () => void {
    this.listeners.add(cb);
    cb(this.connected);
    return () => this.listeners.delete(cb);
  }

  async call<T = unknown>(
    method: IpcMethod,
    params: Record<string, unknown> = {},
    caps = CAP_ALL,
  ): Promise<T> {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      throw new Error('ui_bridge disconnected');
    }
    const id = this.nextId++;
    const req: IpcRequestEnvelope = { id, method, caps, params };
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, {
        resolve: (v) => resolve(v as T),
        reject,
      });
      this.ws!.send(JSON.stringify(req));
      setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`IPC timeout: ${method}`));
        }
      }, 4000);
    });
  }
}

export const ipc = new KernelIpcClient();
