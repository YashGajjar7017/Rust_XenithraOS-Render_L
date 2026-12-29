import React, { useRef } from 'react';
import { motion } from 'framer-motion';

export interface WindowInstance {
  id: string;
  appId: 'finder' | 'terminal' | 'monitor' | 'editor';
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  minimized: boolean;
  maximized: boolean;
  filePath?: string;
}

interface Props {
  win: WindowInstance;
  focused: boolean;
  zIndex: number;
  themeMode: 'dark' | 'light' | 'nebula';
  onFocus: () => void;
  onClose: () => void;
  onMinimize: () => void;
  onMaximize: () => void;
  onMove: (x: number, y: number) => void;
  children: React.ReactNode;
}

export const WindowFrame: React.FC<Props> = ({
  win,
  focused,
  zIndex,
  themeMode,
  onFocus,
  onClose,
  onMinimize,
  onMaximize,
  onMove,
  children,
}) => {
  const dragOrigin = useRef<{ mx: number; my: number; wx: number; wy: number } | null>(null);

  if (win.minimized) return null;

  const style: React.CSSProperties = win.maximized
    ? { left: 8, top: 38, width: 'calc(100vw - 16px)', height: 'calc(100vh - 116px)', zIndex }
    : { left: win.x, top: win.y, width: win.width, height: win.height, zIndex };

  const glassBg =
    themeMode === 'light'
      ? 'bg-white/75 text-slate-900'
      : themeMode === 'nebula'
      ? 'bg-indigo-950/65 text-white'
      : 'bg-slate-900/65 text-white';

  const onTitlePointerDown = (e: React.PointerEvent) => {
    if (win.maximized) return;
    onFocus();
    dragOrigin.current = { mx: e.clientX, my: e.clientY, wx: win.x, wy: win.y };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };

  const onTitlePointerMove = (e: React.PointerEvent) => {
    if (!dragOrigin.current) return;
    const dx = e.clientX - dragOrigin.current.mx;
    const dy = e.clientY - dragOrigin.current.my;
    onMove(Math.max(0, dragOrigin.current.wx + dx), Math.max(32, dragOrigin.current.wy + dy));
  };

  const onTitlePointerUp = () => {
    dragOrigin.current = null;
  };

  return (
    <motion.div
      initial={{ opacity: 0, scale: 0.92, y: 18 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.88, y: 24 }}
      transition={{ type: 'spring', stiffness: 420, damping: 32 }}
      onMouseDown={onFocus}
      style={style}
      className={`fixed rounded-2xl overflow-hidden flex flex-col prism-glass ${glassBg} ${
        focused ? 'prism-active-edge' : 'opacity-95'
      }`}
    >
      {/* Titlebar */}
      <div
        onPointerDown={onTitlePointerDown}
        onPointerMove={onTitlePointerMove}
        onPointerUp={onTitlePointerUp}
        onDoubleClick={onMaximize}
        className="h-10 px-4 flex items-center justify-between border-b border-white/10 cursor-grab active:cursor-grabbing shrink-0"
      >
        <div className="flex items-center gap-2">
          <button
            onClick={(e) => {
              e.stopPropagation();
              onClose();
            }}
            title="Close"
            className="w-3.5 h-3.5 rounded-full bg-rose-500 hover:bg-rose-400 transition-transform hover:scale-110 shadow-inner"
          />
          <button
            onClick={(e) => {
              e.stopPropagation();
              onMinimize();
            }}
            title="Minimize"
            className="w-3.5 h-3.5 rounded-full bg-amber-400 hover:bg-amber-300 transition-transform hover:scale-110 shadow-inner"
          />
          <button
            onClick={(e) => {
              e.stopPropagation();
              onMaximize();
            }}
            title="Maximize"
            className="w-3.5 h-3.5 rounded-full bg-emerald-400 hover:bg-emerald-300 transition-transform hover:scale-110 shadow-inner"
          />
        </div>
        <span className="text-xs font-medium tracking-wide opacity-85">{win.title}</span>
        <div className="w-14" />
      </div>

      {/* App Content */}
      <div className="flex-1 min-h-0 overflow-hidden">{children}</div>
    </motion.div>
  );
};
