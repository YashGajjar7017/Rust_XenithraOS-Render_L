import React, { useState } from 'react';
import { ipc } from '../ipc/client';

export const TerminalApp: React.FC = () => {
  const [history, setHistory] = useState<string[]>([
    'XenithraOS Prism Terminal — connected to kernel `termd` over ui_bridge',
    'Type `help`, `ps`, `svcctl list`, `ls /`, `memstat`, or `ai-tune exclusive`.',
    '',
  ]);
  const [input, setInput] = useState('');

  const runCmd = async (e: React.FormEvent) => {
    e.preventDefault();
    const cmd = input.trim();
    if (!cmd) return;
    setInput('');
    if (cmd === 'clear') {
      setHistory([]);
      return;
    }
    try {
      const out = await ipc.call<string>('termd.exec', { cmd });
      setHistory((prev) => [...prev, `xenithra$ ${cmd}`, out.trimEnd()]);
    } catch (err) {
      setHistory((prev) => [...prev, `xenithra$ ${cmd}`, `error: ${(err as Error).message}`]);
    }
  };

  return (
    <div className="h-full flex flex-col bg-black/45 font-mono text-xs p-3">
      <div className="flex-1 overflow-y-auto space-y-1 text-emerald-200/90 whitespace-pre-wrap">
        {history.map((line, i) => (
          <div key={i}>{line}</div>
        ))}
      </div>
      <form onSubmit={runCmd} className="pt-2 border-t border-white/10 flex items-center gap-2">
        <span className="text-cyan-300 font-semibold">xenithra$</span>
        <input
          autoFocus
          value={input}
          onChange={(e) => setInput(e.target.value)}
          placeholder="Enter command..."
          className="flex-1 bg-transparent outline-none text-white"
        />
      </form>
    </div>
  );
};
