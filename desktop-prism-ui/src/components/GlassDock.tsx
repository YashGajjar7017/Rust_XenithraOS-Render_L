import React from 'react';
import { motion } from 'framer-motion';
import { Activity, FileCode2, FolderOpen, Search, Terminal } from 'lucide-react';
import type { WindowInstance } from './WindowFrame';

interface Props {
  windows: WindowInstance[];
  onLaunch: (appId: WindowInstance['appId']) => void;
  onOpenSpotlight: () => void;
}

const DOCK_ITEMS: Array<{
  id: WindowInstance['appId'];
  label: string;
  gradient: string;
  icon: React.ReactNode;
}> = [
  {
    id: 'finder',
    label: 'Prism Finder',
    gradient: 'from-sky-400 to-blue-600',
    icon: <FolderOpen className="w-6 h-6 text-white" />,
  },
  {
    id: 'terminal',
    label: 'Prism Terminal',
    gradient: 'from-slate-700 to-slate-950',
    icon: <Terminal className="w-6 h-6 text-cyan-300" />,
  },
  {
    id: 'monitor',
    label: 'AI Activity Monitor',
    gradient: 'from-emerald-400 to-teal-600',
    icon: <Activity className="w-6 h-6 text-white" />,
  },
  {
    id: 'editor',
    label: 'Glass Editor',
    gradient: 'from-violet-400 to-indigo-600',
    icon: <FileCode2 className="w-6 h-6 text-white" />,
  },
];

export const GlassDock: React.FC<Props> = ({ windows, onLaunch, onOpenSpotlight }) => {
  return (
    <div className="fixed bottom-3 left-1/2 -translate-x-1/2 z-50">
      <div className="px-3 py-2 rounded-3xl prism-dock bg-slate-900/55 flex items-end gap-3">
        {DOCK_ITEMS.map((item) => {
          const isOpen = windows.some((w) => w.appId === item.id);
          return (
            <motion.button
              key={item.id}
              whileHover={{ scale: 1.24, y: -8 }}
              whileTap={{ scale: 0.94 }}
              transition={{ type: 'spring', stiffness: 450, damping: 24 }}
              onClick={() => onLaunch(item.id)}
              title={item.label}
              className="relative flex flex-col items-center group"
            >
              <div
                className={`w-12 h-12 rounded-2xl bg-gradient-to-br ${item.gradient} flex items-center justify-center shadow-lg border border-white/25`}
              >
                {item.icon}
              </div>
              {isOpen && <span className="w-1.5 h-1.5 rounded-full bg-cyan-300 mt-1" />}
            </motion.button>
          );
        })}

        <div className="w-px h-9 bg-white/15 self-center mx-0.5" />

        <motion.button
          whileHover={{ scale: 1.24, y: -8 }}
          whileTap={{ scale: 0.94 }}
          transition={{ type: 'spring', stiffness: 450, damping: 24 }}
          onClick={onOpenSpotlight}
          title="Spotlight Search"
          className="w-12 h-12 rounded-2xl bg-gradient-to-br from-cyan-400/80 to-violet-500/80 flex items-center justify-center shadow-lg border border-white/25"
        >
          <Search className="w-5 h-5 text-white" />
        </motion.button>
      </div>
    </div>
  );
};
