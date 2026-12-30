import {
  CAP_ALL,
  type IpcMethod,
  type IpcRequestEnvelope,
  type IpcResponseEnvelope,
} from '../../protocol/ts/ipc';

class IslandIpc {
  private ws: WebSocket | null = null;
  private nextId = 1;
  private pending = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();

  connect(url = 'ws://localhost:8765') {
    if (this.ws && this.ws.readyState <= 1) return;
    const ws = new WebSocket(url);
    this.ws = ws;
    ws.onclose = () => setTimeout(() => this.connect(url), 1500);
    ws.onmessage = (ev) => {
      const msg = JSON.parse(String(ev.data)) as IpcResponseEnvelope;
      const p = this.pending.get(msg.id);
      if (p) {
        this.pending.delete(msg.id);
        if (msg.ok) p.resolve(msg.result);
        else p.reject(new Error(msg.error ?? 'IPC error'));
      }
    };
  }

  async call<T = unknown>(method: IpcMethod, params: Record<string, unknown> = {}): Promise<T> {
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      throw new Error('ipc_bridge disconnected');
    }
    const id = this.nextId++;
    const req: IpcRequestEnvelope = { id, method, caps: CAP_ALL, params };
    return new Promise<T>((resolve, reject) => {
      this.pending.set(id, { resolve: (v) => resolve(v as T), reject });
      this.ws!.send(JSON.stringify(req));
    });
  }
}

export const islandIpc = new IslandIpc();
