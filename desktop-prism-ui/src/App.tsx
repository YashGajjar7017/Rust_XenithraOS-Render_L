import { useEffect, useState } from 'react';
import { AnimatePresence } from 'framer-motion';
import { ipc } from './ipc/client';
import { TopMenuBar } from './components/TopMenuBar';
import { GlassDock } from './components/GlassDock';
import { Spotlight } from './components/Spotlight';
import { WindowFrame, type WindowInstance } from './components/WindowFrame';
import { FinderApp } from './apps/FinderApp';
import { TerminalApp } from './apps/TerminalApp';
import { ActivityMonitorApp } from './apps/ActivityMonitorApp';
import { EditorApp } from './apps/EditorApp';

export function App() {
  const [connected, setConnected] = useState(false);
  const [themeMode, setThemeMode] = useState<'dark' | 'light' | 'nebula'>('dark');
  const [spotlightOpen, setSpotlightOpen] = useState(false);
  const [windows, setWindows] = useState<WindowInstance[]>([
    {
      id: 'w-finder',
      appId: 'finder',
      title: 'Prism Finder',
      x: 90,
      y: 66,
      width: 640,
      height: 410,
      minimized: false,
      maximized: false,
    },
    {
      id: 'w-monitor',
      appId: 'monitor',
      title: 'AI Activity Monitor',
      x: 470,
      y: 110,
      width: 540,
      height: 430,
      minimized: false,
      maximized: false,
    },
  ]);

  useEffect(() => {
    ipc.connect();
    return ipc.onStatusChange(setConnected);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.altKey || e.metaKey) && e.code === 'Space') {
        e.preventDefault();
        setSpotlightOpen((v) => !v);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const focusWin = (id: string) => {
    setWindows((prev) => {
      const target = prev.find((w) => w.id === id);
      if (!target) return prev;
      return [...prev.filter((w) => w.id !== id), { ...target, minimized: false }];
    });
  };

  const launchApp = (appId: WindowInstance['appId'], filePath?: string) => {
    const existing = windows.find((w) => w.appId === appId && !filePath);
    if (existing) {
      focusWin(existing.id);
      return;
    }
    const titles: Record<WindowInstance['appId'], string> = {
      finder: 'Prism Finder',
      terminal: 'Prism Terminal',
      monitor: 'AI Activity Monitor',
      editor: 'Glass Editor',
    };
    const id = `w-${appId}-${Date.now()}`;
    ipc.call('procd.spawn', { name: appId }).catch(() => {});
    setWindows((prev) => [
      ...prev,
      {
        id,
        appId,
        title: titles[appId],
        x: 120 + (prev.length * 32) % 180,
        y: 72 + (prev.length * 28) % 140,
        width: appId === 'finder' ? 660 : 560,
        height: 420,
        minimized: false,
        maximized: false,
        filePath,
      },
    ]);
  };

  const wallpaperBg =
    themeMode === 'light'
      ? 'radial-gradient(circle at 20% 25%, #a5f3fc 0%, transparent 45%), radial-gradient(circle at 80% 35%, #ddd6fe 0%, transparent 48%), linear-gradient(135deg, #e0f2fe 0%, #f1f5f9 100%)'
      : themeMode === 'nebula'
      ? 'radial-gradient(circle at 25% 20%, rgba(168,85,247,0.45) 0%, transparent 45%), radial-gradient(circle at 75% 70%, rgba(56,189,248,0.38) 0%, transparent 50%), linear-gradient(145deg, #09051a 0%, #1e1042 100%)'
      : 'radial-gradient(circle at 22% 28%, rgba(56,224,210,0.34) 0%, transparent 45%), radial-gradient(circle at 74% 38%, rgba(99,102,241,0.38) 0%, transparent 48%), radial-gradient(circle at 52% 80%, rgba(14,165,233,0.28) 0%, transparent 45%), linear-gradient(160deg, #050a18 0%, #0b1630 100%)';

  const activeTitle = windows[windows.length - 1]?.title ?? 'Desktop';

  return (
    <div style={{ background: wallpaperBg }} className="w-screen h-screen relative overflow-hidden">
      <TopMenuBar
        connected={connected}
        activeTitle={activeTitle}
        themeMode={themeMode}
        onThemeChange={setThemeMode}
        onOpenSpotlight={() => setSpotlightOpen(true)}
      />

      <AnimatePresence>
        {windows.map((w, idx) => (
          <WindowFrame
            key={w.id}
            win={w}
            focused={idx === windows.length - 1}
            zIndex={10 + idx}
            themeMode={themeMode}
            onFocus={() => focusWin(w.id)}
            onClose={() => setWindows((prev) => prev.filter((x) => x.id !== w.id))}
            onMinimize={() =>
              setWindows((prev) => prev.map((x) => (x.id === w.id ? { ...x, minimized: true } : x)))
            }
            onMaximize={() =>
              setWindows((prev) =>
                prev.map((x) => (x.id === w.id ? { ...x, maximized: !x.maximized } : x)),
              )
            }
            onMove={(nx, ny) =>
              setWindows((prev) => prev.map((x) => (x.id === w.id ? { ...x, x: nx, y: ny } : x)))
            }
          >
            {w.appId === 'finder' && (
              <FinderApp onOpenFile={(fp) => launchApp('editor', fp)} />
            )}
            {w.appId === 'terminal' && <TerminalApp />}
            {w.appId === 'monitor' && <ActivityMonitorApp />}
            {w.appId === 'editor' && <EditorApp initialPath={w.filePath} />}
          </WindowFrame>
        ))}
      </AnimatePresence>

      <GlassDock
        windows={windows}
        onLaunch={(id) => launchApp(id)}
        onOpenSpotlight={() => setSpotlightOpen(true)}
      />

      <Spotlight
        open={spotlightOpen}
        onClose={() => setSpotlightOpen(false)}
        onLaunch={launchApp}
      />
    </div>
  );
}
export default App;
