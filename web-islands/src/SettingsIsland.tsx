import { useEffect, useState } from 'react';
import { Cpu, RefreshCw, Sliders } from 'lucide-react';
import { islandIpc } from './ipc';
import type { AiPolicyStatus, ServiceStatus } from '../../protocol/ts/ipc';

export function SettingsIsland() {
  const [ai, setAi] = useState<AiPolicyStatus | null>(null);
  const [svcs, setSvcs] = useState<ServiceStatus[]>([]);
  const [dpiScale, setDpiScale] = useState(100);
  const [theme, setTheme] = useState<'Dark Prism' | 'Light Mica'>('Dark Prism');

  const refresh = async () => {
    try {
      const [a, s] = await Promise.all([
        islandIpc.call<AiPolicyStatus>('ai_policyd.status'),
        islandIpc.call<ServiceStatus[]>('svcmgr.list'),
      ]);
      setAi(a);
      setSvcs(s);
    } catch {
      // Waiting for bridge
    }
  };

  useEffect(() => {
    refresh();
    const t = setInterval(refresh, 2000);
    return () => clearInterval(t);
  }, []);

  const toggleAi = async () => {
    if (!ai) return;
    await islandIpc.call('ai_policyd.set_mode', { exclusive: !ai.exclusive_ai_mode });
    refresh();
  };

  const restartSvc = async (name: string) => {
    await islandIpc.call('svcmgr.action', { op: 'restart', name });
    refresh();
  };

  return (
    <div className="h-screen p-4 overflow-y-auto space-y-4 text-xs">
      <div className="p-3 rounded-xl island-glass flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Sliders className="w-4 h-4 text-cyan-300" />
          <span className="font-semibold text-sm">System Settings Island</span>
        </div>
        <div className="flex items-center gap-2">
          {(['Dark Prism', 'Light Mica'] as const).map((t) => (
            <button
              key={t}
              onClick={() => setTheme(t)}
              className={`px-2.5 py-1 rounded-lg border ${
                theme === t ? 'bg-cyan-500/25 border-cyan-400' : 'bg-white/5 border-white/10'
              }`}
            >
              {t}
            </button>
          ))}
        </div>
      </div>

      {/* Display DPI Scaling */}
      <div className="p-3 rounded-xl island-glass flex items-center justify-between">
        <span>Display DPI Scaling: {dpiScale}%</span>
        <input
          type="range"
          min={100}
          max={200}
          step={25}
          value={dpiScale}
          onChange={(e) => setDpiScale(Number(e.target.value))}
          className="w-40 accent-cyan-400"
        />
      </div>

      {/* AI Policy Engine */}
      <div className="p-3 rounded-xl island-glass flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <Cpu className="w-4 h-4 text-cyan-300" />
          <div>
            <div className="font-medium">ai_policyd — {ai?.model_name ?? 'Connecting...'}</div>
            <div className="text-[11px] text-white/60">
              Epoch {ai?.epoch ?? 0} • Eviction Weight {ai?.eviction_weight ?? 100} • Inference {ai?.inference_us ?? 0} µs
            </div>
          </div>
        </div>
        <button
          onClick={toggleAi}
          className={`px-3 py-1.5 rounded-lg font-medium ${
            ai?.exclusive_ai_mode ? 'bg-cyan-400 text-slate-950' : 'bg-white/15 text-white'
          }`}
        >
          {ai?.exclusive_ai_mode ? 'Exclusive AI: ON' : 'Mode: Advisory'}
        </button>
      </div>

      {/* svcmgr Service DAG List */}
      <div className="p-3 rounded-xl island-glass space-y-2">
        <div className="font-semibold">svcmgr Service Graph</div>
        <div className="grid grid-cols-2 gap-2">
          {svcs.map((s) => (
            <div key={s.name} className="px-2.5 py-1.5 rounded-lg bg-black/30 flex items-center justify-between">
              <span className="font-mono">
                {s.name} <span className="text-emerald-300">[{s.state}]</span>
              </span>
              <button
                onClick={() => restartSvc(s.name)}
                className="p-1 rounded hover:bg-white/10 text-sky-300"
                title="Restart service"
              >
                <RefreshCw className="w-3.5 h-3.5" />
              </button>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
