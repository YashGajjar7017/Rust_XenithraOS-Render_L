import React, { useEffect, useState } from 'react';
import { Cpu, Search, SlidersHorizontal, Wifi, WifiOff } from 'lucide-react';
import { ipc } from '../ipc/client';
import type { AiPolicyStatus } from '../../../protocol/ts/ipc';

interface Props {
  connected: boolean;
  activeTitle: string;
  themeMode: 'dark' | 'light' | 'nebula';
  onThemeChange: (m: 'dark' | 'light' | 'nebula') => void;
  onOpenSpotlight: () => void;
}

export const TopMenuBar: React.FC<Props> = ({
  connected,
  activeTitle,
  themeMode,
  onThemeChange,
  onOpenSpotlight,
}) => {
  const [ccOpen, setCcOpen] = useState(false);
  const [ai, setAi] = useState<AiPolicyStatus | null>(null);
  const [timeStr, setTimeStr] = useState(() => new Date().toLocaleTimeString());

  useEffect(() => {
    const t = setInterval(() => setTimeStr(new Date().toLocaleTimeString()), 1000);
    return () => clearInterval(t);
  }, []);

  useEffect(() => {
    if (!connected) return;
    ipc.call<AiPolicyStatus>('ai_policyd.status').then(setAi).catch(() => {});
  }, [connected, ccOpen]);

  const toggleAi = async () => {
    if (!ai) return;
    await ipc.call('ai_policyd.set_mode', { exclusive: !ai.exclusive_ai_mode });
    const next = await ipc.call<AiPolicyStatus>('ai_policyd.status');
    setAi(next);
  };

  return (
    <>
      <header className="fixed top-0 inset-x-0 h-8 px-4 flex items-center justify-between text-xs z-50 bg-slate-950/45 backdrop-blur-xl border-b border-white/10">
        <div className="flex items-center gap-4">
          <span className="font-semibold tracking-wide bg-gradient-to-r from-cyan-300 via-sky-300 to-violet-300 bg-clip-text text-transparent">
            XenithraOS Prism
          </span>
          <span className="text-white/80 font-medium">{activeTitle}</span>
        </div>

        <div className="flex items-center gap-3">
          <button
            onClick={onOpenSpotlight}
            className="flex items-center gap-1.5 px-2 py-0.5 rounded-md hover:bg-white/10 transition"
            title="Spotlight (Alt+Space)"
          >
            <Search className="w-3.5 h-3.5 text-cyan-300" />
            <span className="text-white/70">Spotlight</span>
          </button>

          <div
            className={`flex items-center gap-1 px-2 py-0.5 rounded-full text-[11px] ${
              connected ? 'bg-emerald-500/20 text-emerald-300' : 'bg-rose-500/20 text-rose-300'
            }`}
          >
            {connected ? <Wifi className="w-3 h-3" /> : <WifiOff className="w-3 h-3" />}
            <span>{connected ? 'ui_bridge Live' : 'Offline'}</span>
          </div>

          <button
            onClick={() => setCcOpen((v) => !v)}
            className="flex items-center gap-1 px-2 py-0.5 rounded-md hover:bg-white/10 transition"
          >
            <SlidersHorizontal className="w-3.5 h-3.5 text-sky-300" />
            <span>Control</span>
          </button>

          <span className="font-mono text-white/80">{timeStr}</span>
        </div>
      </header>

      {ccOpen && (
        <div className="fixed top-10 right-3 w-72 p-4 rounded-2xl prism-glass bg-slate-900/75 z-50 space-y-3 text-xs">
          <div className="font-semibold text-white/90">Control Center</div>
          <div className="space-y-1.5">
            <div className="text-white/60">Appearance</div>
            <div className="grid grid-cols-3 gap-1.5">
              {(['dark', 'light', 'nebula'] as const).map((m) => (
                <button
                  key={m}
                  onClick={() => onThemeChange(m)}
                  className={`py-1.5 rounded-lg capitalize border transition ${
                    themeMode === m
                      ? 'bg-cyan-500/30 border-cyan-400 text-white'
                      : 'bg-white/5 border-white/10 text-white/70 hover:bg-white/10'
                  }`}
                >
                  {m}
                </button>
              ))}
            </div>
          </div>

          <div className="pt-2 border-t border-white/10 flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Cpu className="w-4 h-4 text-cyan-300" />
              <div>
                <div className="font-medium">AI Policy Engine</div>
                <div className="text-[11px] text-white/60">
                  {ai?.exclusive_ai_mode ? 'Exclusive Compute' : 'Balanced Advisory'}
                </div>
              </div>
            </div>
            <button
              onClick={toggleAi}
              className={`px-2.5 py-1 rounded-full font-medium transition ${
                ai?.exclusive_ai_mode ? 'bg-cyan-500 text-slate-950' : 'bg-white/15 text-white'
              }`}
            >
              {ai?.exclusive_ai_mode ? 'ON' : 'AUTO'}
            </button>
          </div>
        </div>
      )}
    </>
  );
};
