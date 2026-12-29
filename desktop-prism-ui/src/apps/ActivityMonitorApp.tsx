import React, { useEffect, useState } from 'react';
import { RefreshCw, Skull } from 'lucide-react';
import { ipc } from '../ipc/client';
import type { AiPolicyStatus, ProcessInfo, ServiceStatus } from '../../../protocol/ts/ipc';

export const ActivityMonitorApp: React.FC = () => {
  const [procs, setProcs] = useState<ProcessInfo[]>([]);
  const [svcs, setSvcs] = useState<ServiceStatus[]>([]);
  const [ai, setAi] = useState<AiPolicyStatus | null>(null);
  const [latencyHist, setLatencyHist] = useState<number[]>([12, 16, 14, 19, 15, 13, 14, 16]);

  const poll = async () => {
    try {
      const [p, s, a] = await Promise.all([
        ipc.call<ProcessInfo[]>('procd.list'),
        ipc.call<ServiceStatus[]>('svcmgr.list'),
        ipc.call<AiPolicyStatus>('ai_policyd.status'),
      ]);
      setProcs(p);
      setSvcs(s);
      setAi(a);
      setLatencyHist((prev) => [...prev.slice(-23), Math.max(4, a.inference_us || 14)]);
    } catch {
      // Bridge offline
    }
  };

  useEffect(() => {
    poll();
    const id = setInterval(poll, 1500);
    return () => clearInterval(id);
  }, []);

  const killProc = async (pid: number) => {
    await ipc.call('procd.kill', { pid });
    poll();
  };

  const restartSvc = async (name: string) => {
    await ipc.call('svcmgr.action', { op: 'restart', name });
    poll();
  };

  const toggleAiMode = async () => {
    if (!ai) return;
    await ipc.call('ai_policyd.set_mode', { exclusive: !ai.exclusive_ai_mode });
    poll();
  };

  return (
    <div className="h-full overflow-y-auto p-3 space-y-3 text-xs">
      {/* AI Policy Card */}
      <div className="p-3 rounded-xl bg-white/5 border border-white/10 flex items-center justify-between">
        <div>
          <div className="font-semibold text-cyan-300">
            ai_policyd — {ai?.model_name ?? 'Connecting...'}
          </div>
          <div className="text-[11px] opacity-70 mt-0.5">
            Epoch {ai?.epoch ?? 0} • Inference {ai?.inference_us ?? 0} µs • Eviction {ai?.eviction_weight ?? 100} •
            Ring Dropped {ai?.ring_dropped ?? 0}
          </div>
        </div>
        <button
          onClick={toggleAiMode}
          className={`px-3 py-1.5 rounded-lg font-medium transition ${
            ai?.exclusive_ai_mode ? 'bg-cyan-400 text-slate-950' : 'bg-white/15 text-white'
          }`}
        >
          {ai?.exclusive_ai_mode ? 'Exclusive AI: ON' : 'Mode: Advisory'}
        </button>
      </div>

      {/* Live Telemetry Bar Chart */}
      <div className="p-3 rounded-xl bg-black/25 border border-white/10">
        <div className="text-[11px] opacity-60 mb-2">AI Policy Inference Latency (µs)</div>
        <div className="h-14 flex items-end gap-1">
          {latencyHist.map((v, i) => (
            <div
              key={i}
              style={{ height: `${Math.min(100, Math.max(12, v * 2))}%` }}
              className="flex-1 rounded-t bg-gradient-to-t from-cyan-500 to-violet-400 opacity-85"
            />
          ))}
        </div>
      </div>

      {/* svcmgr Service Graph */}
      <div className="p-3 rounded-xl bg-white/5 border border-white/10">
        <div className="font-semibold mb-2">svcmgr Supervised Services</div>
        <div className="grid grid-cols-2 gap-1.5">
          {svcs.map((s) => (
            <div key={s.name} className="px-2.5 py-1.5 rounded-lg bg-black/25 flex items-center justify-between">
              <div>
                <span className="font-mono font-medium">{s.name}</span>
                <span className="ml-2 text-[10px] text-emerald-300">{s.state} ({s.restarts})</span>
              </div>
              <button
                onClick={() => restartSvc(s.name)}
                title="Restart Service"
                className="p-1 rounded hover:bg-white/10 text-sky-300"
              >
                <RefreshCw className="w-3.5 h-3.5" />
              </button>
            </div>
          ))}
        </div>
      </div>

      {/* procd Processes */}
      <div className="p-3 rounded-xl bg-white/5 border border-white/10">
        <div className="font-semibold mb-2">procd Active Processes</div>
        <div className="space-y-1">
          {procs.map((p) => (
            <div key={p.pid} className="px-2.5 py-1 rounded-lg bg-black/20 flex items-center justify-between font-mono">
              <span>
                #{p.pid} {p.name}
              </span>
              <div className="flex items-center gap-3">
                <span className="opacity-65">{p.rss_kb} KB</span>
                <span className="text-cyan-300">{p.cpu_pct}%</span>
                <button
                  onClick={() => killProc(p.pid)}
                  disabled={p.pid <= 2}
                  className="p-1 rounded hover:bg-rose-500/30 text-rose-300 disabled:opacity-30"
                  title="Kill Process"
                >
                  <Skull className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
