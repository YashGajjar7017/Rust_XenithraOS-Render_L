import React, { useEffect, useState } from 'react';
import { motion } from 'framer-motion';
import { FileText, Search, Terminal } from 'lucide-react';
import { ipc } from '../ipc/client';
import type { DirEntryInfo } from '../../../protocol/ts/ipc';
import type { WindowInstance } from './WindowFrame';

interface Props {
  open: boolean;
  onClose: () => void;
  onLaunch: (appId: WindowInstance['appId'], filePath?: string) => void;
}

export const Spotlight: React.FC<Props> = ({ open, onClose, onLaunch }) => {
  const [query, setQuery] = useState('');
  const [files, setFiles] = useState<string[]>([]);

  useEffect(() => {
    if (!open) return;
    (async () => {
      try {
        const docs = await ipc.call<DirEntryInfo[]>('vfsd.list_dir', { path: '/Documents' });
        const desk = await ipc.call<DirEntryInfo[]>('vfsd.list_dir', { path: '/Desktop' });
        setFiles([
          ...docs.filter((d) => !d.is_dir).map((d) => `/Documents/${d.name}`),
          ...desk.filter((d) => !d.is_dir).map((d) => `/Desktop/${d.name}`),
        ]);
      } catch {
        setFiles([]);
      }
    })();
  }, [open]);

  if (!open) return null;

  const apps: Array<{ id: WindowInstance['appId']; name: string }> = [
    { id: 'finder', name: 'Prism Finder' },
    { id: 'terminal', name: 'Prism Terminal' },
    { id: 'monitor', name: 'AI Activity Monitor' },
    { id: 'editor', name: 'Glass Text Editor' },
  ];

  const q = query.toLowerCase();
  const matchedApps = apps.filter((a) => a.name.toLowerCase().includes(q));
  const matchedFiles = files.filter((f) => f.toLowerCase().includes(q));

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-50 bg-black/40 backdrop-blur-sm flex items-start justify-center pt-28"
    >
      <motion.div
        initial={{ opacity: 0, scale: 0.94, y: -12 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        onClick={(e) => e.stopPropagation()}
        className="w-[540px] rounded-2xl prism-glass bg-slate-900/80 overflow-hidden"
      >
        <div className="flex items-center gap-3 px-4 py-3.5 border-b border-white/10">
          <Search className="w-5 h-5 text-cyan-300" />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search apps, vfsd files, or type a command..."
            className="flex-1 bg-transparent outline-none text-sm text-white placeholder-white/40"
          />
        </div>

        <div className="max-h-72 overflow-y-auto p-2 space-y-1 text-xs">
          {matchedApps.map((a) => (
            <button
              key={a.id}
              onClick={() => {
                onLaunch(a.id);
                onClose();
              }}
              className="w-full px-3 py-2 rounded-xl hover:bg-white/10 flex items-center gap-2.5 text-left"
            >
              <Terminal className="w-4 h-4 text-cyan-300" />
              <span className="font-medium">{a.name}</span>
              <span className="ml-auto text-white/40">Application</span>
            </button>
          ))}
          {matchedFiles.map((f) => (
            <button
              key={f}
              onClick={() => {
                onLaunch('editor', f);
                onClose();
              }}
              className="w-full px-3 py-2 rounded-xl hover:bg-white/10 flex items-center gap-2.5 text-left"
            >
              <FileText className="w-4 h-4 text-sky-300" />
              <span>{f}</span>
              <span className="ml-auto text-white/40">vfsd File</span>
            </button>
          ))}
        </div>
      </motion.div>
    </div>
  );
};
