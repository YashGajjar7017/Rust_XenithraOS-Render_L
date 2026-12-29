import React, { useEffect, useState } from 'react';
import { Save } from 'lucide-react';
import { ipc } from '../ipc/client';

interface Props {
  initialPath?: string;
}

export const EditorApp: React.FC<Props> = ({ initialPath = '/Documents/welcome.txt' }) => {
  const [path, setPath] = useState(initialPath);
  const [content, setContent] = useState('');
  const [status, setStatus] = useState('Ready');

  useEffect(() => {
    setPath(initialPath);
    ipc
      .call<string>('vfsd.read_file', { path: initialPath })
      .then((c) => {
        setContent(c);
        setStatus('Loaded from vfsd');
      })
      .catch(() => setStatus('New buffer'));
  }, [initialPath]);

  const save = async () => {
    try {
      await ipc.call('vfsd.write_file', { path, content });
      setStatus('Saved to vfsd');
    } catch (e) {
      setStatus(`Error: ${(e as Error).message}`);
    }
  };

  return (
    <div className="h-full flex flex-col text-xs">
      <div className="px-3 py-2 border-b border-white/10 flex items-center gap-2 bg-white/5">
        <button
          onClick={save}
          className="px-3 py-1 rounded-lg bg-cyan-500 hover:bg-cyan-400 text-slate-950 font-semibold flex items-center gap-1.5"
        >
          <Save className="w-3.5 h-3.5" /> Save
        </button>
        <input
          value={path}
          onChange={(e) => setPath(e.target.value)}
          className="flex-1 px-2.5 py-1 rounded-lg bg-black/25 border border-white/10 font-mono outline-none"
        />
        <span className="opacity-65">{status}</span>
      </div>
      <textarea
        value={content}
        onChange={(e) => setContent(e.target.value)}
        className="flex-1 p-3 bg-black/25 font-mono text-xs outline-none resize-none leading-relaxed"
      />
    </div>
  );
};
