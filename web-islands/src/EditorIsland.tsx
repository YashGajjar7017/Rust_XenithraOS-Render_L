import { useEffect, useState } from 'react';
import { Save } from 'lucide-react';
import { islandIpc } from './ipc';

export function EditorIsland() {
  const [path, setPath] = useState('/Documents/welcome.txt');
  const [content, setContent] = useState('');
  const [status, setStatus] = useState('Ready');

  const load = async (target: string) => {
    try {
      const c = await islandIpc.call<string>('vfsd.read_file', { path: target });
      setContent(c);
      setStatus('Loaded from vfsd');
    } catch (e) {
      setStatus((e as Error).message);
    }
  };

  useEffect(() => {
    load(path);
  }, []);

  const save = async () => {
    try {
      await islandIpc.call('vfsd.write_file', { path, content });
      setStatus('Saved to vfsd');
    } catch (e) {
      setStatus((e as Error).message);
    }
  };

  return (
    <div className="h-screen p-3 flex flex-col gap-2 text-xs">
      <div className="p-2 rounded-xl island-glass flex items-center gap-2">
        <button
          onClick={save}
          className="px-3 py-1 rounded-lg bg-cyan-400 text-slate-950 font-semibold flex items-center gap-1"
        >
          <Save className="w-3.5 h-3.5" /> Save
        </button>
        <input
          value={path}
          onChange={(e) => setPath(e.target.value)}
          className="flex-1 px-2 py-1 rounded-lg bg-black/30 border border-white/10 font-mono outline-none"
        />
        <button onClick={() => load(path)} className="px-2.5 py-1 rounded-lg bg-white/10 hover:bg-white/20">
          Open
        </button>
        <span className="text-white/60">{status}</span>
      </div>
      <textarea
        value={content}
        onChange={(e) => setContent(e.target.value)}
        className="flex-1 p-3 rounded-xl island-glass font-mono outline-none resize-none"
      />
    </div>
  );
}
