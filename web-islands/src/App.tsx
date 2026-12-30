import { useEffect } from 'react';
import { islandIpc } from './ipc';
import { SettingsIsland } from './SettingsIsland';
import { EditorIsland } from './EditorIsland';

export function App() {
  useEffect(() => {
    islandIpc.connect();
    // Never trap global OS shortcuts (Alt+Tab, Alt+Space) inside WebView island
    const onKey = (e: KeyboardEvent) => {
      if (e.altKey && (e.code === 'Tab' || e.code === 'Space')) {
        e.preventDefault();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const params = new URLSearchParams(window.location.search);
  const island = params.get('island') ?? 'settings';

  return island === 'editor' ? <EditorIsland /> : <SettingsIsland />;
}

export default App;
