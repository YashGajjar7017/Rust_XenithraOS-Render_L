import React, { useEffect, useState } from 'react';
import { FilePlus, Folder, FolderPlus, FileText, Trash2, ArrowUp } from 'lucide-react';
import { ipc } from '../ipc/client';
import type { DirEntryInfo } from '../../../protocol/ts/ipc';

interface Props {
  onOpenFile: (path: string) => void;
}

export const FinderApp: React.FC<Props> = ({ onOpenFile }) => {
  const [path, setPath] = useState('/');
  const [entries, setEntries] = useState<DirEntryInfo[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [preview, setPreview] = useState<string>('');
  const [newName, setNewName] = useState('');

  const refresh = async (target = path) => {
    try {
      const list = await ipc.call<DirEntryInfo[]>('vfsd.list_dir', { path: target });
      setEntries(list);
    } catch {
      setEntries([]);
    }
  };

  useEffect(() => {
    refresh(path);
  }, [path]);

  const joinPath = (name: string) => (path === '/' ? `/${name}` : `${path}/${name}`);

  const handleSelect = async (e: DirEntryInfo) => {
    setSelected(e.name);
    if (!e.is_dir) {
      try {
        const text = await ipc.call<string>('vfsd.read_file', { path: joinPath(e.name) });
        setPreview(text);
      } catch {
        setPreview('');
      }
    } else {
      setPreview(`${e.name}/ (${e.size} items)`);
    }
  };

  const handleMkdir = async () => {
    const n = newName.trim() || 'NewFolder';
    await ipc.call('vfsd.mkdir', { parent: path, name: n });
    setNewName('');
    refresh();
  };

  const handleNewFile = async () => {
    const n = newName.trim() || 'note.txt';
    await ipc.call('vfsd.write_file', { path: joinPath(n), content: 'Created from Prism Finder\n' });
    setNewName('');
    refresh();
  };

  const handleDelete = async () => {
    if (!selected) return;
    await ipc.call('vfsd.delete', { parent: path, name: selected });
    setSelected(null);
    setPreview('');
    refresh();
  };

  const up = () => {
    if (path === '/') return;
    const idx = path.lastIndexOf('/');
    setPath(idx <= 0 ? '/' : path.slice(0, idx));
  };

  return (
    <div className="h-full flex flex-col text-xs">
      {/* Toolbar */}
      <div className="px-3 py-2 border-b border-white/10 flex items-center gap-2 bg-white/5">
        <button onClick={up} className="p-1.5 rounded-lg hover:bg-white/10" title="Up">
          <ArrowUp className="w-4 h-4" />
        </button>
        <div className="px-3 py-1 rounded-lg bg-black/25 border border-white/10 font-mono flex-1">
          {path}
        </div>
        <input
          value={newName}
          onChange={(e) => setNewName(e.target.value)}
          placeholder="Name..."
          className="w-28 px-2 py-1 rounded-lg bg-black/25 border border-white/10 outline-none"
        />
        <button onClick={handleMkdir} className="px-2 py-1 rounded-lg bg-white/10 hover:bg-white/20 flex items-center gap-1">
          <FolderPlus className="w-3.5 h-3.5 text-amber-300" /> Dir
        </button>
        <button onClick={handleNewFile} className="px-2 py-1 rounded-lg bg-white/10 hover:bg-white/20 flex items-center gap-1">
          <FilePlus className="w-3.5 h-3.5 text-sky-300" /> File
        </button>
        <button onClick={handleDelete} disabled={!selected} className="p-1.5 rounded-lg bg-rose-500/20 hover:bg-rose-500/40 disabled:opacity-40">
          <Trash2 className="w-3.5 h-3.5 text-rose-300" />
        </button>
      </div>

      {/* Main Split */}
      <div className="flex-1 flex min-h-0">
        {/* Sidebar */}
        <aside className="w-36 border-r border-white/10 p-2 space-y-1 bg-black/15">
          <div className="text-[10px] uppercase tracking-wider opacity-50 px-2 py-1">Favorites</div>
          {['/', '/Desktop', '/Documents', '/Programs', '/System'].map((fav) => (
            <button
              key={fav}
              onClick={() => setPath(fav)}
              className={`w-full text-left px-2.5 py-1.5 rounded-lg transition ${
                path === fav ? 'bg-cyan-500/25 text-cyan-200' : 'hover:bg-white/10 opacity-80'
              }`}
            >
              {fav === '/' ? 'Root (/)' : fav.slice(1)}
            </button>
          ))}
        </aside>

        {/* Entries */}
        <div className="flex-1 p-3 overflow-y-auto grid grid-cols-3 gap-2 content-start">
          {entries.map((e) => (
            <button
              key={e.name}
              onClick={() => handleSelect(e)}
              onDoubleClick={() => (e.is_dir ? setPath(joinPath(e.name)) : onOpenFile(joinPath(e.name)))}
              className={`p-3 rounded-xl flex flex-col items-center gap-1.5 border transition ${
                selected === e.name
                  ? 'bg-cyan-500/20 border-cyan-400/50'
                  : 'bg-white/5 border-white/5 hover:bg-white/10'
              }`}
            >
              {e.is_dir ? (
                <Folder className="w-8 h-8 text-amber-300" />
              ) : (
                <FileText className="w-8 h-8 text-sky-300" />
              )}
              <span className="truncate w-full text-center font-medium">{e.name}</span>
              <span className="text-[10px] opacity-50">{e.is_dir ? `${e.size} items` : `${e.size} B`}</span>
            </button>
          ))}
        </div>

        {/* Preview Pane */}
        <div className="w-48 border-l border-white/10 p-3 bg-black/15 overflow-y-auto">
          <div className="text-[10px] uppercase tracking-wider opacity-50 mb-2">Preview</div>
          <pre className="whitespace-pre-wrap font-mono text-[11px] opacity-80">
            {preview || 'Select a file to preview or double-click to edit.'}
          </pre>
        </div>
      </div>
    </div>
  );
};
