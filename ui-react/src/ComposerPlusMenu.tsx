// @ts-nocheck
import React, { useEffect, useRef, useState } from 'react';

const ic = (paths) => ({ className = 'w-4 h-4' }) => (
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" className={className} aria-hidden="true">
    {paths}
  </svg>
);

const PlusI = ic(<><path d="M5 12h14" /><path d="M12 5v14" /></>);
const ClipI = ic(<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48" />);
const FolderPlusI = ic(<><path d="M12 10v6" /><path d="M9 13h6" /><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" /></>);
const VideoI = ic(<><path d="m16 13 5.223 3.482a.5.5 0 0 0 .777-.416V7.87a.5.5 0 0 0-.752-.432L16 10.5" /><rect x="2" y="6" width="14" height="12" rx="2" /></>);
const PaletteI = ic(<><circle cx="13.5" cy="6.5" r=".5" fill="currentColor" /><circle cx="17.5" cy="10.5" r=".5" fill="currentColor" /><circle cx="8.5" cy="7.5" r=".5" fill="currentColor" /><circle cx="6.5" cy="12.5" r=".5" fill="currentColor" /><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z" /></>);
const PlugI = ic(<><path d="M12 22v-5" /><path d="M9 8V2" /><path d="M15 8V2" /><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z" /></>);
const ResearchI = ic(<><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z" /><circle cx="11.5" cy="14.5" r="2.5" /><path d="M13.3 16.3 15 18" /></>);
const BrainI = ic(<><path d="M12 5a3 3 0 1 0-5.997.125 4 4 0 0 0-2.526 5.77 4 4 0 0 0 .556 6.588A4 4 0 1 0 12 18Z" /><path d="M12 5a3 3 0 1 1 5.997.125 4 4 0 0 1 2.526 5.77 4 4 0 0 1-.556 6.588A4 4 0 1 1 12 18Z" /><path d="M15 13a4.5 4.5 0 0 1-3-4 4.5 4.5 0 0 1-3 4" /></>);
const ChevRightI = ic(<path d="m9 18 6-6-6-6" />);
const CheckI = ic(<path d="M20 6 9 17l-5-5" />);
const WarnI = ic(<><path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z" /><path d="M12 9v4" /><path d="M12 17h.01" /></>);

const DESIGN_SYSTEMS = [
  { id: 'editorial', label: 'Editorial', hint: 'OpenDesign html-ppt / editorial layout' },
  { id: 'minimal', label: 'Minimal', hint: 'Clean Swiss typography & whitespace' },
  { id: 'technical', label: 'Technical', hint: 'Structured docs, diagrams & code' },
  { id: 'dashboard', label: 'Dashboard', hint: 'ECharts & KPI card grids' },
  { id: 'slides', label: 'Slides', hint: '16:9 presentation deck' },
];

export function ComposerPlusMenu({
  placement = 'bottom',
  onUploadFiles,
  onAddFolder,
  onRecordSkill,
  designSystem,
  onSelectDesignSystem,
  plugins = [],
  pluginWarningCount = 0,
  onTogglePlugin,
  onOpenPlugins,
  researchEnabled = false,
  onToggleResearch,
  memoryEnabled = true,
  onToggleMemory,
  onOpenChange,
  buttonClassName = 'w-7 h-7 rounded-full bg-indigo-50/70 hover:bg-indigo-100 flex items-center justify-center text-[#635BFF] transition cursor-pointer',
}) {
  const [open, setOpen] = useState(false);
  const [sub, setSub] = useState(null); // 'design' | 'plugins' | null
  const rootRef = useRef(null);
  const fileRef = useRef(null);

  useEffect(() => {
    onOpenChange?.(open);
  }, [open, onOpenChange]);

  useEffect(() => {
    if (!open) { setSub(null); return; }
    const onDown = (e) => {
      if (rootRef.current && !rootRef.current.contains(e.target)) setOpen(false);
    };
    const onKey = (e) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onDown);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  // Ctrl+U shortcut triggers Upload or add files when this composer is mounted
  useEffect(() => {
    const onKey = (e) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'u') {
        e.preventDefault();
        fileRef.current?.click();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const posClass = placement === 'top' ? 'bottom-full mb-2 left-0' : 'top-full mt-2 left-0';
  const row = 'w-full flex items-center gap-2.5 px-3 py-1.5 text-[13px] text-slate-700 hover:bg-indigo-50/70 hover:text-slate-900 rounded-lg transition text-left cursor-pointer';

  return (
    <div ref={rootRef} className="relative inline-flex items-center">
      <input
        ref={fileRef}
        type="file"
        multiple
        className="hidden"
        onChange={(e) => {
          const files = Array.from(e.target.files || []);
          e.target.value = '';
          if (files.length && onUploadFiles) onUploadFiles(files);
          setOpen(false);
        }}
      />

      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-label="Add context or tools"
        aria-expanded={open}
        title="Add files, folder, skills, plugins or memory"
        className={buttonClassName}
      >
        <PlusI className="w-4 h-4" />
      </button>

      {open && (
        <div
          role="menu"
          className={`absolute ${posClass} w-64 bg-white rounded-2xl shadow-xl shadow-indigo-500/10 border border-indigo-100 p-1.5 z-40`}
        >
          {/* Group 1: Files, Folder, Record Skill */}
          <button
            type="button"
            role="menuitem"
            onClick={() => fileRef.current?.click()}
            className={row}
          >
            <ClipI className="w-4 h-4 text-slate-500 shrink-0" />
            <span className="flex-1 truncate">Upload or add files</span>
            <span className="text-[11px] text-slate-400 font-medium">Ctrl+U</span>
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => { setOpen(false); onAddFolder?.(); }}
            className={row}
          >
            <FolderPlusI className="w-4 h-4 text-slate-500 shrink-0" />
            <span className="flex-1 truncate">Add folder</span>
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => { setOpen(false); onRecordSkill?.(); }}
            className={row}
          >
            <VideoI className="w-4 h-4 text-slate-500 shrink-0" />
            <span className="flex-1 truncate">Record a skill</span>
          </button>

          <div className="my-1.5 border-t border-indigo-50" />

          {/* Group 2: Design system & Plugins (with submenus) */}
          <div className="relative" onMouseEnter={() => setSub('design')}>
            <button
              type="button"
              role="menuitem"
              onClick={() => setSub(sub === 'design' ? null : 'design')}
              className={row}
            >
              <PaletteI className="w-4 h-4 text-slate-500 shrink-0" />
              <span className="flex-1 truncate">Design system</span>
              {designSystem && <span className="text-[10px] font-semibold text-[#635BFF] bg-indigo-50 px-1.5 py-0.5 rounded-md">{designSystem}</span>}
              <ChevRightI className="w-3.5 h-3.5 text-slate-400 shrink-0" />
            </button>

            {sub === 'design' && (
              <div className="absolute left-full top-0 ml-1.5 w-56 bg-white rounded-2xl shadow-xl shadow-indigo-500/10 border border-indigo-100 p-1.5 z-50">
                <p className="px-2.5 py-1 text-[10px] font-bold uppercase tracking-wider text-slate-400">OpenDesign Style</p>
                {DESIGN_SYSTEMS.map((ds) => {
                  const active = designSystem === ds.id;
                  return (
                    <button
                      key={ds.id}
                      type="button"
                      onClick={() => {
                        onSelectDesignSystem?.(active ? null : ds.id);
                        setOpen(false);
                      }}
                      className={row}
                    >
                      <div className="flex-1 min-w-0">
                        <div className={`text-xs ${active ? 'font-bold text-[#635BFF]' : 'font-medium text-slate-700'}`}>{ds.label}</div>
                        <div className="text-[10px] text-slate-400 truncate">{ds.hint}</div>
                      </div>
                      {active && <CheckI className="w-3.5 h-3.5 text-[#635BFF] shrink-0" />}
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          <div className="relative" onMouseEnter={() => setSub('plugins')}>
            <button
              type="button"
              role="menuitem"
              onClick={() => setSub(sub === 'plugins' ? null : 'plugins')}
              className={row}
            >
              <PlugI className="w-4 h-4 text-slate-500 shrink-0" />
              <span className="flex-1 truncate">Plugins</span>
              {pluginWarningCount > 0 && (
                <span className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-full bg-slate-100 border border-slate-200/80 text-[11px] font-medium text-slate-600">
                  <WarnI className="w-3 h-3 text-slate-500" />
                  <span>{pluginWarningCount}</span>
                </span>
              )}
              <ChevRightI className="w-3.5 h-3.5 text-slate-400 shrink-0" />
            </button>

            {sub === 'plugins' && (
              <div className="absolute left-full top-0 ml-1.5 w-60 max-h-72 overflow-y-auto bg-white rounded-2xl shadow-xl shadow-indigo-500/10 border border-indigo-100 p-1.5 z-50">
                <p className="px-2.5 py-1 text-[10px] font-bold uppercase tracking-wider text-slate-400">Active Connectors & Skills</p>
                {plugins.slice(0, 8).map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => onTogglePlugin?.(p.id)}
                    className={row}
                  >
                    <span className="flex-1 truncate text-xs">{p.name}</span>
                    {p.installed && <CheckI className="w-3.5 h-3.5 text-[#635BFF] shrink-0" />}
                  </button>
                ))}
                <div className="my-1 border-t border-indigo-50" />
                <button
                  type="button"
                  onClick={() => { setOpen(false); onOpenPlugins?.(); }}
                  className="w-full text-left px-3 py-1.5 text-xs font-semibold text-[#635BFF] hover:bg-indigo-50/70 rounded-lg cursor-pointer"
                >
                  Browse all plugins →
                </button>
              </div>
            )}
          </div>

          <div className="my-1.5 border-t border-indigo-50" />

          {/* Group 3: Research & Memory toggles */}
          <button
            type="button"
            role="menuitem"
            onClick={() => { onToggleResearch?.(); setOpen(false); }}
            className={row}
            onMouseEnter={() => setSub(null)}
          >
            <ResearchI className="w-4 h-4 text-slate-500 shrink-0" />
            <span className="flex-1 truncate">Research</span>
            {researchEnabled && <CheckI className="w-4 h-4 text-[#635BFF] shrink-0" />}
          </button>

          <button
            type="button"
            role="menuitem"
            onClick={() => { onToggleMemory?.(); setOpen(false); }}
            className={row}
            onMouseEnter={() => setSub(null)}
          >
            <BrainI className="w-4 h-4 text-slate-500 shrink-0" />
            <span className="flex-1 truncate">Memory</span>
            {memoryEnabled && <CheckI className="w-4 h-4 text-[#635BFF] shrink-0" />}
          </button>
        </div>
      )}
    </div>
  );
}
