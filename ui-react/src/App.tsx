import React, { useState } from 'react';
import { api, on } from './api';
import { md } from './md';

// Lightweight inline SVG icon wrapper to avoid external React forwardRef version conflicts
const createIcon = (paths) => ({ className = "w-4 h-4", ...props }) => (
  <svg
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    strokeWidth="2"
    strokeLinecap="round"
    strokeLinejoin="round"
    className={className}
    {...props}
  >
    {paths}
  </svg>
);

const Home = createIcon(<><path d="m3 9 9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><polyline points="9 22 9 12 15 12 15 22"/></>);
const Search = createIcon(<><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></>);
const FolderKanban = createIcon(<><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z"/><path d="M8 10v4"/><path d="M12 10v2"/><path d="M16 10v6"/></>);
const FileText = createIcon(<><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M10 9H8"/><path d="M16 13H8"/><path d="M16 17H8"/></>);
const Clock = createIcon(<><circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/></>);
const Puzzle = createIcon(<><path d="M19.439 7.85c-.049.322.059.648.289.878l1.568 1.568c.47.47.706 1.087.706 1.704s-.235 1.233-.706 1.704l-1.611 1.611a.98.98 0 0 1-.837.276c-.47-.07-.802-.48-.968-.925a2.501 2.501 0 1 0-3.214 3.214c.446.166.855.497.925.968a.979.979 0 0 1-.276.837l-1.61 1.61a2.404 2.404 0 0 1-1.705.707 2.402 2.402 0 0 1-1.704-.706l-1.568-1.568a1.026 1.026 0 0 0-.877-.29c-.493.074-.84.504-1.02.968a2.5 2.5 0 1 1-3.237-3.237c.464-.18.894-.527.967-1.02a1.026 1.026 0 0 0-.289-.877l-1.568-1.568A2.402 2.402 0 0 1 1.998 12c0-.617.236-1.234.706-1.704L4.23 8.77c.24-.24.581-.353.917-.303.515.077.877.528 1.073 1.01a2.5 2.5 0 1 0 3.259-3.259c-.482-.196-.933-.558-1.01-1.073-.05-.336.062-.676.303-.917l1.525-1.525A2.402 2.402 0 0 1 12 1.998c.617 0 1.234.236 1.704.706l1.568 1.568c.23.23.556.338.877.29.493-.074.84-.504 1.02-.968a2.5 2.5 0 1 1 3.237 3.237c-.464.18-.894.527-.967 1.02Z"/></>);
const Settings = createIcon(<><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></>);
const ChevronLeft = createIcon(<><path d="m15 18-6-6 6-6"/></>);
const ChevronRight = createIcon(<><path d="m9 18 6-6-6-6"/></>);
const Bell = createIcon(<><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/></>);
const HelpCircle = createIcon(<><circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/></>);
const Sparkles = createIcon(<><path d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .963 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.963 0z"/><path d="M20 3v4"/><path d="M22 5h-4"/></>);
const Plus = createIcon(<><path d="M5 12h14"/><path d="M12 5v14"/></>);
const Mic = createIcon(<><path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" x2="12" y1="19" y2="22"/></>);
const SlidersHorizontal = createIcon(<><line x1="21" x2="14" y1="4" y2="4"/><line x1="10" x2="3" y1="4" y2="4"/><line x1="21" x2="12" y1="12" y2="12"/><line x1="8" x2="3" y1="12" y2="12"/><line x1="21" x2="16" y1="20" y2="20"/><line x1="12" x2="3" y1="20" y2="20"/><line x1="14" x2="14" y1="2" y2="6"/><line x1="8" x2="8" y1="10" y2="14"/><line x1="16" x2="16" y1="18" y2="22"/></>);
const ArrowRight = createIcon(<><path d="M5 12h14"/><path d="m12 5 7 7-7 7"/></>);
const Globe = createIcon(<><circle cx="12" cy="12" r="10"/><path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"/><path d="M2 12h20"/></>);
const ExternalLink = createIcon(<><path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/></>);
const X = createIcon(<><path d="M18 6 6 18"/><path d="m6 6 12 12"/></>);
const ChevronDown = createIcon(<><path d="m6 9 6 6 6-6"/></>);
const ChevronUp = createIcon(<><path d="m18 15-6-6-6 6"/></>);
const MoreHorizontal = createIcon(<><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/></>);
const LayoutGrid = createIcon(<><rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/></>);
const List = createIcon(<><line x1="8" x2="21" y1="6" y2="6"/><line x1="8" x2="21" y1="12" y2="12"/><line x1="8" x2="21" y1="18" y2="18"/><line x1="3" x2="3.01" y1="6" y2="6"/><line x1="3" x2="3.01" y1="12" y2="12"/><line x1="3" x2="3.01" y1="18" y2="18"/></>);
const CheckCircle2 = createIcon(<><circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/></>);
const Briefcase = createIcon(<><path d="M16 20V4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16"/><rect width="20" height="14" x="2" y="6" rx="2"/></>);
const Heart = createIcon(<><path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z"/></>);
const BarChart3 = createIcon(<><path d="M3 3v18h18"/><path d="M18 17V9"/><path d="M13 17V5"/><path d="M8 17v-3"/></>);
const Wallet = createIcon(<><path d="M19 7V4a1 1 0 0 0-1-1H5a2 2 0 0 0 0 4h15a1 1 0 0 1 1 1v4h-3a2 2 0 0 0 0 4h3a1 1 0 0 0 1-1v-2a1 1 0 0 0-1-1"/><path d="M3 5v14a2 2 0 0 0 2 2h15a1 1 0 0 0 1-1v-4"/></>);
const Plane = createIcon(<><path d="M17.8 19.2 16 11l3.5-3.5C21 6 21.5 4 21 3c-1-.5-3 0-4.5 1.5L13 8 4.8 6.2c-.5-.1-.9.1-1.1.5l-.3.5c-.2.5-.1 1 .3 1.3L9 12l-2 3H4l-1 1 3 2 2 3 1-1v-3l3-2 3.5 5.3c.3.4.8.5 1.3.3l.5-.2c.4-.3.6-.7.5-1.2z"/></>);
const Send = createIcon(<><path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/></>);
const Folder = createIcon(<><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></>);
const File = createIcon(<><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/></>);
const Upload = createIcon(<><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" x2="12" y1="3" y2="15"/></>);
const FolderPlus = createIcon(<><path d="M12 10v6"/><path d="M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></>);
const Table = createIcon(<><path d="M12 3v18"/><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18"/><path d="M3 15h18"/></>);
const Undo2 = createIcon(<><path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5v0a5.5 5.5 0 0 1-5.5 5.5H11"/></>);
const Redo2 = createIcon(<><path d="m15 14 5-5-5-5"/><path d="M20 9H9.5A5.5 5.5 0 0 0 4 14.5v0A5.5 5.5 0 0 0 9.5 20H13"/></>);
const HardDrive = createIcon(<><line x1="22" x2="2" y1="12" y2="12"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/><line x1="6" x2="6.01" y1="16" y2="16"/><line x1="10" x2="10.01" y1="16" y2="16"/></>);
const Monitor = createIcon(<><rect width="20" height="14" x="2" y="3" rx="2"/><line x1="8" x2="16" y1="21" y2="21"/><line x1="12" x2="12" y1="17" y2="21"/></>);
const Download = createIcon(<><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" x2="12" y1="15" y2="3"/></>);
const ImageIcon = createIcon(<><rect width="18" height="18" x="3" y="3" rx="2" ry="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/></>);
const Tag = createIcon(<><path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z"/><circle cx="7.5" cy="7.5" r=".5" fill="currentColor"/></>);
const Layers = createIcon(<><path d="m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"/><path d="m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"/><path d="m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"/></>);
const Code2 = createIcon(<><path d="m18 16 4-4-4-4"/><path d="m6 8-4 4 4 4"/><path d="m14.5 4-5 16"/></>);
const PenTool = createIcon(<><path d="M15.707 21.293a1 1 0 0 1-1.414 0l-1.586-1.586a1 1 0 0 1 0-1.414l5.586-5.586a1 1 0 0 1 1.414 0l1.586 1.586a1 1 0 0 1 0 1.414z"/><path d="m18 13-1.375-6.874a1 1 0 0 0-.746-.776L3.235 2.028a1 1 0 0 0-1.207 1.207L5.35 15.879a1 1 0 0 0 .776.746L13 18"/><path d="m2.3 2.3 7.286 7.286"/><circle cx="11" cy="11" r="2"/></>);
const Play = createIcon(<><polygon points="6 3 20 12 6 21 6 3"/></>);
const Pause = createIcon(<><rect x="14" y="4" width="4" height="16" rx="1"/><rect x="6" y="4" width="4" height="16" rx="1"/></>);
const Plug = createIcon(<><path d="M12 22v-5"/><path d="M9 8V2"/><path d="M15 8V2"/><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"/></>);
const Cpu = createIcon(<><rect width="16" height="16" x="4" y="4" rx="2"/><rect width="6" height="6" x="9" y="9" rx="1"/><path d="M15 2v2"/><path d="M15 20v2"/><path d="M2 15h2"/><path d="M2 9h2"/><path d="M20 15h2"/><path d="M20 9h2"/><path d="M9 2v2"/><path d="M9 20v2"/></>);
const LayoutDashboard = createIcon(<><rect width="7" height="9" x="3" y="3" rx="1"/><rect width="7" height="5" x="14" y="3" rx="1"/><rect width="7" height="9" x="14" y="12" rx="1"/><rect width="7" height="5" x="3" y="16" rx="1"/></>);
const FileSpreadsheet = createIcon(<><path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M8 13h2"/><path d="M14 13h2"/><path d="M8 17h2"/><path d="M14 17h2"/></>);
const FolderOpen = createIcon(<><path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/></>);
const Shapes = createIcon(<><path d="M8.3 10a.7.7 0 0 1-.626-1.079L11.4 3a.7.7 0 0 1 1.198-.043L16.3 8.9a.7.7 0 0 1-.572 1.1Z"/><rect x="3" y="14" width="7" height="7" rx="1"/><circle cx="17.5" cy="17.5" r="3.5"/></>);
const Zap = createIcon(<><path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/></>);
const Check = createIcon(<><path d="M20 6 9 17l-5-5"/></>);
const Key = createIcon(<><path d="m15.5 7.5 2.3 2.3a1 1 0 0 0 1.4 0l2.1-2.1a1 1 0 0 0 0-1.4L19 4"/><path d="m21 2-9.6 9.6"/><circle cx="7.5" cy="15.5" r="5.5"/></>);
const Activity = createIcon(<><path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/></>);
const Terminal = createIcon(<><polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/></>);
const User = createIcon(<><path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/></>);
const Camera = createIcon(<><path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"/><circle cx="12" cy="13" r="3"/></>);
const ShieldCheck = createIcon(<><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/><path d="m9 12 2 2 4-4"/></>);
const Save = createIcon(<><path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7"/><path d="M7 3v4a1 1 0 0 0 1 1h7"/></>);
const MessageSquare = createIcon(<><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></>);
const Palette = createIcon(<><circle cx="13.5" cy="6.5" r=".5" fill="currentColor"/><circle cx="17.5" cy="10.5" r=".5" fill="currentColor"/><circle cx="8.5" cy="7.5" r=".5" fill="currentColor"/><circle cx="6.5" cy="12.5" r=".5" fill="currentColor"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z"/></>);
const Presentation = createIcon(<><path d="M2 3h20"/><path d="M21 3v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V3"/><path d="m7 21 5-5 5 5"/></>);
const ArrowUpDown = createIcon(<><path d="m21 16-4 4-4-4"/><path d="M17 20V4"/><path d="m3 8 4-4 4 4"/><path d="M7 4v16"/></>);
const FilterIcon = createIcon(<><polygon points="22 3 2 3 10 12.46 10 19 14 21 14 12.46 22 3"/></>);
const BadgeCheck = createIcon(<><path d="M3.85 8.62a4 4 0 0 1 4.78-4.77 4 4 0 0 1 6.74 0 4 4 0 0 1 4.78 4.78 4 4 0 0 1 0 6.74 4 4 0 0 1-4.77 4.78 4 4 0 0 1-6.75 0 4 4 0 0 1-4.78-4.77 4 4 0 0 1 0-6.76Z"/><path d="m9 12 2 2 4-4"/></>);

/**
 * Custom Musaid AI Logo Icon matching the brand's warm-to-indigo interlocking ribbon mark
 */
const WokSpaceLogo = ({ className = "w-7 h-7" }) => (
  <svg viewBox="0 0 36 28" fill="none" xmlns="http://www.w3.org/2000/svg" className={className}>
    <defs>
      <linearGradient id="grad1" x1="0" y1="0" x2="18" y2="28" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#FF8A00" />
        <stop offset="100%" stopColor="#FF2E93" />
      </linearGradient>
      <linearGradient id="grad2" x1="14" y1="0" x2="36" y2="28" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stopColor="#635BFF" />
        <stop offset="100%" stopColor="#3B82F6" />
      </linearGradient>
    </defs>
    <rect x="2" y="4" width="12" height="20" rx="6" transform="rotate(-25 8 14)" fill="url(#grad1)" />
    <rect x="12" y="4" width="12" height="20" rx="6" transform="rotate(25 18 14)" fill="url(#grad2)" opacity="0.9" />
    <rect x="20" y="4" width="12" height="20" rx="6" transform="rotate(-25 26 14)" fill="#7C69EF" opacity="0.85" />
  </svg>
);

// Unified Homepage Atmospheric Canvas Style shared across all views
const UNIFIED_CANVAS_BG = {
  background:
    'radial-gradient(circle at 18% 12%, rgba(254, 215, 226, 0.45) 0%, transparent 45%), radial-gradient(circle at 82% 20%, rgba(199, 210, 254, 0.55) 0%, transparent 50%), radial-gradient(circle at 50% 85%, rgba(224, 231, 255, 0.45) 0%, transparent 60%), #FAF9FE'
};

export default function App() {
  // Active primary navigation screen
  const [activeView, setActiveView] = useState('home');
  const [viewHistory, setViewHistory] = useState(['home']);
  const [historyIndex, setHistoryIndex] = useState(0);

  // User Profile State & Modal
  const [isProfileModalOpen, setIsProfileModalOpen] = useState(false);
  const [profileSavedToast, setProfileSavedToast] = useState(false);
  const [userProfile, setUserProfile] = useState({
    name: 'Raju',
    mobile: '+971 50 482 9104',
    email: 'raju@musaid.ai',
    bio: 'Product & Data Specialist based in Dubai. Building AI-native workflows with Musaid AI.',
    avatarGradient: 'from-[#635BFF] to-[#7C69EF]',
    avatarImage: ''
  });

  // Settings View States
  const [settingsTab, setSettingsTab] = useState('providers');
  const [llmProviders, setLlmProviders] = useState([
    { id: 'anthropic', name: 'Anthropic (Opus 5.5 / Claude 3.5)', authType: 'OAuth', connected: true, apiKey: 'sk-ant-api03-••••••••••••91a', statusText: 'Connected via OAuth (raju@musaid.ai)' },
    { id: 'openai', name: 'OpenAI (GPT-4o / o3)', authType: 'API Key', connected: true, apiKey: 'sk-proj-••••••••••••48x', statusText: 'API Key Verified · Tier 4' },
    { id: 'google', name: 'Google Gemini (Gemini 3 Flash / Pro)', authType: 'OAuth', connected: true, apiKey: 'AIzaSy••••••••••••72q', statusText: 'Connected via Google Workspace OAuth' },
    { id: 'openrouter', name: 'OpenRouter / Local Ollama', authType: 'API Key', connected: false, apiKey: '', statusText: 'Not configured' },
  ]);
  const [editingProviderId, setEditingProviderId] = useState(null);
  const [tempApiKey, setTempApiKey] = useState('');

  // Observability & Usage Timeframe
  const [obsTimeframe, setObsTimeframe] = useState('Week');
  const [otelExportEnabled, setOtelExportEnabled] = useState(true);

  // Core Harness Markdown Files
  const [activeCoreFile, setActiveCoreFile] = useState('user.md');
  const [coreSavedNotice, setCoreSavedNotice] = useState(false);
  const [coreFiles, setCoreFiles] = useState({
    'user.md': `# user.md — User Context & Preferences\n\n- **Name:** Raju\n- **Location:** Dubai, United Arab Emirates (GST / UTC+4)\n- **Primary Focus:** Tech & Data roles in MENA (Keeta, Talabat, Careem, Emirates)\n- **Communication Style:** Direct, structured bullet points, metric-driven.\n- **Default Currency:** AED (United Arab Emirates Dirham)`,
    'soul.md': `# soul.md — Musaid AI Persona & Tone\n\n- **Identity:** Musaid AI — Your proactive coworker at your desk.\n- **Voice:** Encouraging, sharp, pragmatic, and high-energy without fluff.\n- **Behavior:** Anticipate follow-up actions (e.g., offering to sync plans to Tasks or Sheets).\n- **Boundaries:** Never fabricate metrics or URLs; ask before executing external actions when Approval is set to "Ask First".`,
    'memory.md': `# memory.md — Persistent Long-Term Memory\n\n- [2026-11-25] Applied to Keeta for Data Analyst role in Dubai.\n- [2026-11-26] Interview scheduled with Talabat for Business Analyst.\n- [2026-11-27] Shortlisted at Careem for Product Analyst.\n- [Preference] Keep resumes strictly 1-2 pages and ATS keyword optimized.`,
    'agent.md': `# agent.md — Harness Execution & Tool Rules\n\n- **Primary Reasoning Model:** Opus 5.5 (Default Effort: Medium)\n- **Browser Copilot:** Use Built-in Browser context before querying external search.\n- **Artifact Generation:** Automatically create interactive Artifacts for reports, roadmaps, and dashboards.\n- **Telemetry:** Emit OpenTelemetry (OTel) spans for every tool call and token batch.`
  });

  // Dynamic time-based greeting
  const [dynamicGreeting, setDynamicGreeting] = useState({
    headline: "Good morning — let's grind! ⚡",
    subline: "Musaid AI · Your Coworker at your desk"
  });

  React.useEffect(() => {
    const updateGreeting = () => {
      const hour = new Date().getHours();
      let timePart = "Good morning";
      let emoji = "☀️";
      let phrases = ["let's grind!", "what's cooking?", "ready to crush today?"];

      if (hour >= 5 && hour < 12) {
        timePart = "Good morning";
        emoji = "☀️";
        phrases = ["let's grind!", "what's cooking?", "ready to build something great?"];
      } else if (hour >= 12 && hour < 17) {
        timePart = "Good afternoon";
        emoji = "🚀";
        phrases = ["what's cooking?", "let's keep the momentum!", "time to ship!"];
      } else if (hour >= 17 && hour < 22) {
        timePart = "Good evening";
        emoji = "✨";
        phrases = ["what's cooking?", "wrapping up or deep focus?", "let's finish strong!"];
      } else {
        timePart = "Hello, night owl";
        emoji = "🦉";
        phrases = ["let's grind!", "what's cooking tonight?", "late-night build mode!"];
      }

      const randomPhrase = phrases[Math.floor(Math.random() * phrases.length)];
      setDynamicGreeting({
        headline: `${timePart}, ${randomPhrase} ${emoji}`,
        subline: "Musaid AI — Your Coworker at your desk"
      });
    };

    updateGreeting();
  }, []);

  // Global Search Modal (⌘K)
  const [isSearchOpen, setIsSearchOpen] = useState(false);
  const [globalSearchQuery, setGlobalSearchQuery] = useState('');

  // Agent Notifications Tray State
  const [isNotificationsOpen, setIsNotificationsOpen] = useState(false);
  const [notificationFilter, setNotificationFilter] = useState('All');
  const [agentNotifications, setAgentNotifications] = useState([
    {
      id: 'notif-1',
      type: 'completed',
      badge: 'Task Completed',
      title: 'Inspect latest Musaid repo commit finished',
      detail: 'Opus 5.5 ran 2 commands, verified Supabase RLS policies, and synced MEMORY.md.',
      time: '4m ago',
      unread: true,
      targetView: 'ai-chat',
      threadId: 'chat-agentic'
    },
    {
      id: 'notif-2',
      type: 'scheduled',
      badge: 'Scheduled Run',
      title: 'Daily Dubai AI & Data role scan completed',
      detail: 'Found 14 new matching jobs on LinkedIn (Keeta, Talabat, Careem) ready to sync.',
      time: '28m ago',
      unread: true,
      targetView: 'scheduled'
    },
    {
      id: 'notif-3',
      type: 'approval',
      badge: 'Approval Needed',
      title: 'Auto-apply & update Career Tracker Sheet?',
      detail: 'Musaid Agent prepared 3 tailored applications for Dubai roles and awaits confirmation.',
      time: '1h ago',
      unread: true,
      targetView: 'sheets',
      requiresApproval: true
    },
    {
      id: 'notif-4',
      type: 'artifact',
      badge: 'Artifact Ready',
      title: 'Dubai Hiring Trends 2026 report generated',
      detail: 'Interactive benchmark artifact saved under Your Artifacts with salary percentiles.',
      time: '2h ago',
      unread: false,
      targetView: 'artifacts'
    },
    {
      id: 'notif-5',
      type: 'completed',
      badge: 'Task Completed',
      title: 'ATS Resume Keywords optimized',
      detail: 'Updated "Optimize resume with Dubai keywords" and moved card to review.',
      time: 'Yesterday',
      unread: false,
      targetView: 'tasks'
    }
  ]);

  const unreadNotificationsCount = agentNotifications.filter((n) => n.unread).length;

  const markAllNotificationsRead = () => {
    setAgentNotifications((prev) => prev.map((n) => ({ ...n, unread: false })));
  };

  const handleNotificationAction = (notif) => {
    setAgentNotifications((prev) =>
      prev.map((n) => (n.id === notif.id ? { ...n, unread: false } : n))
    );
    if (notif.threadId) {
      setActiveChatThreadId(notif.threadId);
    }
    setIsNotificationsOpen(false);
    navigateTo(notif.targetView);
  };

  const handleApproveNotification = (e, notifId) => {
    e.stopPropagation();
    setAgentNotifications((prev) =>
      prev.map((n) =>
        n.id === notifId
          ? {
              ...n,
              unread: false,
              requiresApproval: false,
              badge: 'Approved & Synced',
              type: 'completed',
              detail: 'Approved! Synced 3 Dubai applications into Career Sheets.'
            }
          : n
      )
    );
  };

  // Home Prompt Bar states
  const [activePromptTab, setActivePromptTab] = useState('Ask Anything');
  const [promptInput, setPromptInput] = useState('');

  // Artifacts View states
  const [artifactsList, setArtifactsList] = useState([
    { id: 'art-1', title: 'Untitled', category: 'Docs', owner: 'Yours', updated: '11h ago', timestamp: 11, previewStyle: 'doc-blank', summary: 'Draft workspace document ready for structured AI notes and specifications.' },
    { id: 'art-2', title: 'Musaid Brand & UI Tokens', category: 'Design System', owner: 'Yours', updated: '12h ago', timestamp: 12, previewStyle: 'wokspace-brand', summary: 'Brand identity blocks, color tokens, and layout grid system for Musaid AI.' },
    { id: 'art-3', title: 'OneSpace — Macro Reverse-Engineering Blueprint', category: 'Docs', owner: 'Yours', updated: '14h ago', timestamp: 14, previewStyle: 'onespace-doc', summary: 'Recreate Macro’s product model and patterns as OneSpace without forking legacy code.' },
    { id: 'art-4', title: 'OneSpace — Reimagined UI (ClickUp-style)', category: 'Design', owner: 'Shared with you', updated: '14h ago', timestamp: 15, previewStyle: 'clickup-ui', summary: 'Multi-pane productivity suite wireframe with sidebar spaces, browser copilot, and kanban boards.' },
    { id: 'art-5', title: 'Untitled', category: 'Sheets', owner: 'Yours', updated: 'Nov 27', timestamp: 48, previewStyle: 'sheet-grid', summary: 'Structured relational table template with automated status formulas and KPI rollups.' },
    { id: 'art-6', title: 'Musaid Product Site Review', category: 'Slides', owner: 'Shared with you', updated: 'Nov 27', timestamp: 50, previewStyle: 'site-review', summary: 'Landing page messaging audit: "A chatbot answers. Musaid delivers." hero section review.' },
    { id: 'art-7', title: 'Dubai Hiring Trends 2026', category: 'Data', owner: 'Yours', updated: 'Nov 25', timestamp: 96, previewStyle: 'onespace-doc', summary: 'Comprehensive breakdown of UAE tech & AI salaries across Keeta, Talabat, and Careem.' },
    { id: 'art-8', title: 'Agentic Harness Architecture', category: 'Whiteboard', owner: 'Shared with you', updated: 'Nov 24', timestamp: 120, previewStyle: 'clickup-ui', summary: 'Visual system diagram connecting OTel telemetry, MEMORY.md, and Composio tool execution.' },
  ]);
  const [artifactPrompt, setArtifactPrompt] = useState('');
  const [selectedArtifact, setSelectedArtifact] = useState(null);
  const [artifactOwnerTab, setArtifactOwnerTab] = useState('All');
  const [artifactSearchQuery, setArtifactSearchQuery] = useState('');
  const [artifactCategoryFilter, setArtifactCategoryFilter] = useState('All');
  const [artifactSortBy, setArtifactSortBy] = useState('recent');
  const [artifactViewLayout, setArtifactViewLayout] = useState('grid');
  const [artifactPage, setArtifactPage] = useState(1);
  const artifactsPerPage = 6;

  // Scheduled Jobs states
  const [schedulePrompt, setSchedulePrompt] = useState('');
  const [scheduledJobs, setScheduledJobs] = useState([
    { id: 'sch-1', title: 'Scan Dubai AI & Data roles on LinkedIn', schedule: 'Daily · 9:00 AM', source: 'LinkedIn Copilot', status: 'Active', lastRun: '2h ago' },
    { id: 'sch-2', title: 'Summarize UAE tech market newsletter', schedule: 'Every Mon · 8:30 AM', source: 'Gmail Digest', status: 'Active', lastRun: '2d ago' },
    { id: 'sch-3', title: 'Sync application statuses to Career Sheets', schedule: 'Daily · 6:00 PM', source: 'Sheets Automation', status: 'Paused', lastRun: 'Yesterday' },
  ]);

  // Plugin Marketplace states
  const [marketplaceTab, setMarketplaceTab] = useState('All');
  const [pluginSearchQuery, setPluginSearchQuery] = useState('');
  const [pluginSortBy, setPluginSortBy] = useState('popular');
  const [pluginStatusFilter, setPluginStatusFilter] = useState('All');
  const [pluginPage, setPluginPage] = useState(1);
  const [isAddPluginMenuOpen, setIsAddPluginMenuOpen] = useState(false);
  const [isAddPluginModalOpen, setIsAddPluginModalOpen] = useState(false);
  const [customPluginName, setCustomPluginName] = useState('');
  const [customPluginDesc, setCustomPluginDesc] = useState('');
  const [customPluginCategory, setCustomPluginCategory] = useState('Connectors');
  const pluginsPerPage = 10;

  const [marketplaceItems, setMarketplaceItems] = useState([
    { id: 'plg-1', category: 'Connectors', name: 'Canva', author: 'By Canva', desc: 'Search, create, autofill, and export Canva designs', installed: false, popularity: 1, iconBg: 'bg-gradient-to-br from-cyan-400 to-indigo-600 text-white', iconText: 'C' },
    { id: 'plg-2', category: 'Connectors', name: 'Notion', author: 'By Notion', desc: 'Connect your Notion workspace to search, update, and...', installed: false, popularity: 2, iconBg: 'bg-indigo-950 text-white', iconText: 'N' },
    { id: 'plg-3', category: 'Connectors', name: 'Google Docs', author: 'By Google', desc: 'Edit, comment on, and summarize your documents', installed: true, popularity: 3, iconBg: 'bg-blue-600 text-white', iconText: 'G' },
    { id: 'plg-4', category: 'Connectors', name: 'Google Slides', author: 'By Google', desc: 'Read, edit, and add slides to your presentations', installed: false, popularity: 4, iconBg: 'bg-amber-400 text-slate-900', iconText: 'S' },
    { id: 'plg-5', category: 'Connectors', name: 'Shopify', author: 'By Shopify', desc: 'Build, manage, and analyze your Shopify store', installed: false, popularity: 5, iconBg: 'bg-emerald-600 text-white', iconText: 'S' },
    { id: 'plg-6', category: 'Connectors', name: 'Linear', author: 'By Linear (Linear Orbit, Inc.)', desc: 'Manage issues, projects & team workflows in Linear', installed: false, popularity: 6, iconBg: 'bg-indigo-900 text-white', iconText: 'L' },
    { id: 'plg-7', category: 'Connectors', name: 'ElevenLabs', author: 'By ElevenLabs', desc: 'Manage your ElevenAgents voice agents in your chat', installed: false, popularity: 7, iconBg: 'bg-indigo-50 text-indigo-700 border border-indigo-100', iconText: 'II' },
    { id: 'plg-8', category: 'Connectors', name: 'vidIQ', author: 'By vidIQ', desc: 'Research and create for YouTube, Instagram & TikTok', installed: false, popularity: 8, iconBg: 'bg-sky-600 text-white', iconText: 'iQ' },
    { id: 'plg-9', category: 'Connectors', name: 'Granola', author: 'By Granola', desc: 'The AI notepad for meetings, now in Musaid. Ask about yo...', installed: false, popularity: 9, iconBg: 'bg-lime-600 text-white', iconText: 'G' },
    { id: 'plg-10', category: 'Connectors', name: 'Metricool Social Media Management', author: 'By Metricool', desc: 'Schedule posts, analyze, and manage social media with AI', installed: false, popularity: 10, iconBg: 'bg-indigo-50 text-indigo-700 border border-indigo-100', iconText: 'M' },
    { id: 'plg-11', category: 'Connectors', name: 'Firecrawl', author: 'By Firecrawl', desc: 'Search and extract web data', installed: true, popularity: 11, iconBg: 'bg-orange-500 text-white', iconText: 'F' },
    { id: 'plg-12', category: 'Connectors', name: 'Asana', author: 'By Asana', desc: 'Connect to Asana to coordinate tasks, projects, and goals', installed: false, popularity: 12, iconBg: 'bg-rose-500 text-white', iconText: 'A' },
    { id: 'plg-13', category: 'Connectors', name: 'PubMed', author: 'By Anthropic', desc: 'Search biomedical literature from PubMed', installed: false, popularity: 13, iconBg: 'bg-blue-800 text-white', iconText: 'M' },
    { id: 'plg-14', category: 'Connectors', name: 'Dropbox', author: 'By Dropbox', desc: 'Search, organize, and take action on your Dropbox content', installed: false, popularity: 14, iconBg: 'bg-sky-500 text-white', iconText: 'D' },
    { id: 'plg-15', category: 'Skills', name: 'ATS Resume Optimizer', author: 'By Musaid AI', desc: 'Rewrites resumes with Dubai & MENA recruiter keywords and ATS scoring', installed: true, popularity: 15, iconBg: 'bg-[#635BFF] text-white', iconText: 'AI' },
    { id: 'plg-16', category: 'Skills', name: 'SQL & BI Data Analyst', author: 'By Musaid AI', desc: 'Generates clean SQL queries, KPI dashboards, and cohort analysis', installed: true, popularity: 16, iconBg: 'bg-[#7C69EF] text-white', iconText: 'BI' },
  ]);

  // ClickUp-style Personal Spaces & Folders hierarchy
  const [personalSpaces, setPersonalSpaces] = useState([
    {
      id: 'space-1',
      name: 'My Space',
      color: 'from-[#635BFF] to-[#7C69EF]',
      initial: 'M',
      folders: [
        {
          id: 'fld-1',
          name: 'Career & Dubai Hunt',
          items: [
            { id: 'it-1', title: 'Optimize Resume for Keeta', type: 'Task', updated: '1h ago' },
            { id: 'it-2', title: 'Dubai Relocation Playbook', type: 'Document', updated: '3h ago' },
            { id: 'it-3', title: '2026 Application Tracker', type: 'Sheets', updated: 'Yesterday' },
          ]
        },
        {
          id: 'fld-2',
          name: 'Product & Strategy',
          items: [
            { id: 'it-4', title: 'System Architecture Canvas', type: 'Whiteboard', updated: '2d ago' },
            { id: 'it-5', title: 'Q4 KPI Overview', type: 'Dashboard', updated: '3d ago' },
            { id: 'it-6', title: 'Interactive Salary Calculator', type: 'Live Artifact', updated: '4d ago' },
          ]
        }
      ]
    }
  ]);
  const [activeSpaceId, setActiveSpaceId] = useState('space-1');
  const [activeFolderId, setActiveFolderId] = useState('fld-1');
  const [expandedSpaces, setExpandedSpaces] = useState({ 'space-1': true });
  const [isCreatingSpace, setIsCreatingSpace] = useState(false);
  const [newSpaceName, setNewSpaceName] = useState('');
  const [isAddingFolder, setIsAddingFolder] = useState(false);
  const [newFolderName, setNewFolderName] = useState('');
  const [newItemTitle, setNewItemTitle] = useState('');
  const [newItemType, setNewItemType] = useState('Task');

  // AI Assistant Chat states + Recent Chats under Personal Space
  const [chatInput, setChatInput] = useState('');
  const [selectedModel, setSelectedModel] = useState('Opus 5.5');
  const [selectedEffort, setSelectedEffort] = useState('Medium');
  const [approvalMode, setApprovalMode] = useState('Auto');
  const [openControlMenu, setOpenControlMenu] = useState(null);
  const [activeChatThreadId, setActiveChatThreadId] = useState('chat-agentic');
  const [expandedThinkingIds, setExpandedThinkingIds] = useState({ 'msg-agent-1': true });

  const defaultThinkingTrace = {
    durationLabel: '4m thinking',
    summaryLabel: 'Ran 2 commands, read a file, edited a file, used 10 tools',
    steps: [
      { kind: 'goal', text: 'Create Goal  Inspect and understand the latest commit in the private Musaid repository, then record a concise report' },
      { kind: 'progress', text: 'Progress updated — 0/4 · Identify the latest commit and changed files' },
      { kind: 'tool', text: 'Composio  COMPOSIO SEARCH TOOLS' },
      { kind: 'tool', text: 'Composio  COMPOSIO MULTI EXECUTE TOOL' },
      { kind: 'tool', text: 'Composio  COMPOSIO REMOTE WORKBENCH' },
      { kind: 'progress', text: 'Progress updated — 1/4 · Inspect the commit diff and relevant repository context' },
      { kind: 'tool', text: 'Composio  COMPOSIO MULTI EXECUTE TOOL' },
      { kind: 'cmd', text: "$ python - <<'PY'" },
      { kind: 'cmd', text: "$ printf '\\n=== Changed/control excerpts ===\\n'" },
      { kind: 'file', text: 'Read  MEMORY.md' },
      { kind: 'tool', text: 'Memory Search  Musaid repository latest commit Zoho Musaid Admin Supabase' },
      { kind: 'file', text: 'Read  MEMORY.md' },
    ]
  };

  const [chatThreads, setChatThreads] = useState([
    {
      id: 'chat-agentic',
      title: 'Inspect latest Musaid repo commit',
      subtitle: 'Agentic Task · 10 tools',
      updated: '12:18 PM',
      messages: [
        {
          id: 'msg-user-1',
          sender: 'user',
          text: 'Inspect the latest commit in the private Musaid repository, cross-check Zoho & Supabase changes in MEMORY.md, and update the harness summary.',
          sentAt: '12:14 PM',
          inputTokens: '418 input tokens'
        },
        {
          id: 'msg-agent-1',
          sender: 'ai',
          sentAt: '12:18 PM',
          modelUsed: 'Opus 5.5',
          outputTokens: '1,284 output tokens',
          thinking: defaultThinkingTrace,
          intro: 'I inspected the latest commit on `main` in the private Musaid repository and reconciled the changes against `MEMORY.md`:',
          sections: [
            {
              title: '1. Commit & Repository Diff Summary',
              bullets: [
                'Updated Zoho CRM webhook sync and Supabase RLS policies for workspace session tokens',
                'Verified OTel span instrumentation across Composio multi-tool execution'
              ]
            },
            {
              title: '2. Harness Memory Synced',
              bullets: [
                'Appended commit hash and Supabase schema notes into MEMORY.md for future runs'
              ]
            }
          ]
        }
      ]
    },
    {
      id: 'chat-dubai',
      title: 'Dubai ATS Job Search Plan',
      subtitle: 'Career Strategy',
      updated: 'Yesterday',
      messages: [
        {
          id: 1,
          sender: 'user',
          text: 'Create a step-by-step plan to get a job in Dubai with ATS optimized resume.',
          sentAt: '10:05 AM',
          inputTokens: '294 input tokens'
        },
        {
          id: 2,
          sender: 'ai',
          sentAt: '10:07 AM',
          modelUsed: 'Claude 3.5 Sonnet',
          outputTokens: '864 output tokens',
          thinking: {
            durationLabel: '1m 42s thinking',
            summaryLabel: 'Ran 1 command, read a file, edited a file, used 4 tools',
            steps: [
              { kind: 'goal', text: 'Create Goal  Build an ATS-optimized UAE job search roadmap for Dubai tech roles' },
              { kind: 'file', text: 'Read  user.md' },
              { kind: 'tool', text: 'Composio  LINKEDIN JOBS SEARCH DUBAI' },
              { kind: 'progress', text: 'Progress updated — 4/4 · Synthesized 3-step Dubai execution plan' },
            ]
          },
          intro: "Here's your personalized job search plan for Dubai:",
          sections: [
            {
              title: '1. Optimize Your Resume (ATS Ready)',
              bullets: [
                'Use relevant keywords for Dubai roles',
                'Keep it concise (1-2 pages)'
              ]
            },
            {
              title: '2. Build a Strong LinkedIn Profile',
              bullets: [
                'Highlight UAE experience & skills',
                'Connect with recruiters in Dubai'
              ]
            },
            {
              title: '3. Apply Strategically',
              bullets: [
                'Target top companies (Keeta, Talabat, Careem)',
                'Use LinkedIn filters: Dubai + Last 24 Hours'
              ]
            }
          ]
        }
      ]
    }
  ]);

  const activeChatThread =
    chatThreads.find((t) => t.id === activeChatThreadId) || chatThreads[0];
  const chatMessages = activeChatThread.messages;

  // Projects states
  const [projectFilter, setProjectFilter] = useState('All');
  const [projectLayout, setProjectLayout] = useState('grid');
  const [projects, setProjects] = useState([
    { id: 1, title: 'Dubai Job Search', tasks: 12, members: 2, progress: 70, status: 'Active', color: 'bg-indigo-100 text-[#635BFF]', barColor: 'bg-[#635BFF]', icon: Briefcase },
    { id: 2, title: 'AI Workspace (Musaid)', tasks: 24, members: 3, progress: 45, status: 'Active', color: 'bg-pink-100 text-pink-600', barColor: 'bg-pink-500', icon: Sparkles },
    { id: 3, title: 'Fitness & Health', tasks: 8, members: 1, progress: 80, status: 'Active', color: 'bg-rose-100 text-rose-600', barColor: 'bg-emerald-500', icon: Heart },
    { id: 4, title: 'Gulf Drug Analytics', tasks: 15, members: 2, progress: 60, status: 'Active', color: 'bg-emerald-100 text-emerald-600', barColor: 'bg-teal-500', icon: BarChart3 },
    { id: 5, title: 'Personal Finance', tasks: 10, members: 1, progress: 30, status: 'Archived', color: 'bg-amber-100 text-amber-600', barColor: 'bg-amber-500', icon: Wallet },
    { id: 6, title: 'Travel Plan – UAE', tasks: 6, members: 1, progress: 20, status: 'Archived', color: 'bg-violet-100 text-[#7C69EF]', barColor: 'bg-[#7C69EF]', icon: Plane },
  ]);
  const [isNewProjectModalOpen, setIsNewProjectModalOpen] = useState(false);
  const [newProjectTitle, setNewProjectTitle] = useState('');

  // Tasks Kanban states
  const [tasks, setTasks] = useState([
    { id: 't1', status: 'todo', title: 'Update resume with Dubai keywords', priority: 'High', date: 'Dec 5' },
    { id: 't2', status: 'todo', title: 'Apply to Keeta', priority: 'Medium', date: 'Dec 6' },
    { id: 't3', status: 'todo', title: 'Prepare for interview', priority: 'Medium', date: 'Dec 6' },
    { id: 't4', status: 'inprogress', title: 'Optimize LinkedIn Profile', priority: 'High', date: 'Dec 4' },
    { id: 't5', status: 'inprogress', title: 'Research companies', priority: 'Medium', date: 'Dec 5' },
    { id: 't6', status: 'inprogress', title: 'Learn UAE labour laws', priority: 'Low', date: 'Dec 6' },
    { id: 't7', status: 'done', title: 'Setup Musaid AI', priority: 'Done', date: 'Dec 1' },
    { id: 't8', status: 'done', title: 'Explore new AI tools', priority: 'Done', date: 'Dec 2' },
    { id: 't9', status: 'done', title: 'Update portfolio', priority: 'Done', date: 'Dec 3' },
  ]);
  const [newTaskInput, setNewTaskInput] = useState('');
  const [isAddingTask, setIsAddingTask] = useState(false);

  // Sheets Spreadsheet states
  const [sheetRows, setSheetRows] = useState([
    { id: 1, company: 'Keeta', role: 'Data Analyst', location: 'Dubai', applyDate: 'Nov 25, 2026', status: 'Applied' },
    { id: 2, company: 'Talabat', role: 'Business Analyst', location: 'Dubai', applyDate: 'Nov 26, 2026', status: 'Interview' },
    { id: 3, company: 'Careem', role: 'Product Analyst', location: 'Dubai', applyDate: 'Nov 27, 2026', status: 'Shortlist' },
    { id: 4, company: 'Gulf Drug', role: 'Data Scientist', location: 'Dubai', applyDate: 'Nov 28, 2026', status: 'Applied' },
  ]);
  const [selectedCell, setSelectedCell] = useState({ row: 1, col: 'company' });

  // Files Explorer states
  const [activeFolder, setActiveFolder] = useState('Documents');
  const [fileSearch, setFileSearch] = useState('');
  const [filesList, setFilesList] = useState([
    { id: 1, name: 'Dubai_Job_Search', type: 'Folder', modified: '2 days ago', size: '—', iconColor: 'text-amber-500 fill-amber-400' },
    { id: 2, name: 'Resume_Optimized.pdf', type: 'PDF', modified: '2 days ago', size: '842 KB', iconColor: 'text-rose-500' },
    { id: 3, name: 'LinkedIn_Strategy.docx', type: 'DOCX', modified: '3 days ago', size: '221 KB', iconColor: 'text-[#635BFF]' },
    { id: 4, name: 'Interview_Notes.txt', type: 'TXT', modified: '3 days ago', size: '12 KB', iconColor: 'text-slate-500' },
    { id: 5, name: 'Project_Report.pptx', type: 'PPTX', modified: '5 days ago', size: '4.1 MB', iconColor: 'text-orange-500' },
  ]);

  // Right Sidebar (Built-in Browser & Context) states
  const [browserUrl, setBrowserUrl] = useState('https://www.linkedin.com/');
  const [linkedInSignedIn, setLinkedInSignedIn] = useState(false);
  const [rightPanelTab, setRightPanelTab] = useState('Work');
  const [accordionOpen, setAccordionOpen] = useState({
    context: false,
    local: false,
    outputs: false
  });
  const [isRightSidebarOpen, setIsRightSidebarOpen] = useState(true);
  const [isMobileSidebarOpen, setIsMobileSidebarOpen] = useState(false);
  // UX refinements: collapsible nav + horizontally resizable right panel
  const [isSidebarCollapsed, setIsSidebarCollapsed] = useState(false);
  const [rightPanelWidth, setRightPanelWidth] = useState(340);
  const resizingRef = React.useRef(false);
  // Real backend data for the right panel / session context
  const [realJobs, setRealJobs] = useState([]);
  const [realArtifacts, setRealArtifacts] = useState([]);
  const [realMemStats, setRealMemStats] = useState(null);
  const [realUsage, setRealUsage] = useState([]);
  const [realTools, setRealTools] = useState([]);

  // Navigation Helper with History
  const navigateTo = (view) => {
    if (view === activeView) return;
    const nextHistory = viewHistory.slice(0, historyIndex + 1);
    nextHistory.push(view);
    setViewHistory(nextHistory);
    setHistoryIndex(nextHistory.length - 1);
    setActiveView(view);
    setIsMobileSidebarOpen(false);
  };

  // Keyboard shortcut ⌘K / Ctrl+K for Global Search
  React.useEffect(() => {
    const onKeyDown = (e) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setIsSearchOpen((prev) => !prev);
      } else if (e.key === 'Escape') {
        setIsSearchOpen(false);
        setIsNotificationsOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  // ---- Real ARH backend integration: stream chat events into threads, load real providers ----
  React.useEffect(() => {
    const unsubs = [];
    const patchLastAi = (chatId, fn) => setChatThreads((prev) => prev.map((th) => {
      if (th.id !== chatId) return th;
      const msgs = [...th.messages];
      for (let i = msgs.length - 1; i >= 0; i--) {
        if (msgs[i].sender === 'ai') { msgs[i] = fn(msgs[i]); break; }
      }
      return { ...th, messages: msgs };
    }));
    unsubs.push(on('chat://delta', ({ chat_id, text }) => patchLastAi(chat_id, (m) => ({ ...m, realText: (m.realText || '') + text, streaming: true }))));
    unsubs.push(on('chat://done', ({ chat_id, model, usage }) => patchLastAi(chat_id, (m) => ({ ...m, streaming: false, modelUsed: model, outputTokens: `${usage?.input_tokens ?? 0} in / ${usage?.output_tokens ?? 0} out tokens` }))));
    unsubs.push(on('chat://error', ({ chat_id, error }) => patchLastAi(chat_id, (m) => ({ ...m, streaming: false, realText: (m.realText || '') + `\n\n*Error: ${error}*` }))));
    api.providers().then((v) => {
      setLlmProviders(v.providers.map((p) => ({
        id: p.id, name: p.id,
        authType: p.kind === 'cli' ? 'Subscription' : (p.has_key ? 'API Key' : 'Local'),
        connected: true, apiKey: '',
        statusText: p.kind === 'cli' ? 'Detected CLI subscription' : (p.has_key ? 'Key in keychain' : (p.preset === 'ollama' ? 'Local Ollama' : 'Configured')),
      })));
    }).catch(() => {});
    return () => { unsubs.forEach((p) => p.then((f) => f())); };
  }, []);

  // Load real backend data for the right panel + session context
  React.useEffect(() => {
    const load = () => {
      api.jobs().then(setRealJobs).catch(() => {});
      api.usage('provider', 30).then((v) => setRealUsage(v.rows || [])).catch(() => {});
      api.memProfile().then((v) => setRealMemStats(v.stats)).catch(() => {});
      api.tools().then(setRealTools).catch(() => {});
      api.jobs().then(async (js) => {
        const arts = [];
        for (const j of js.slice(0, 12)) {
          const v = await api.jobView(j.id).catch(() => null);
          if (v && v.files) for (const f of v.files) arts.push({ job: j.id, title: j.title || j.request, file: f });
        }
        setRealArtifacts(arts);
      }).catch(() => {});
    };
    load();
    const t = setInterval(load, 15000);
    return () => clearInterval(t);
  }, []);

  // Horizontal resize of the right panel via mouse drag
  React.useEffect(() => {
    const onMove = (e) => {
      if (!resizingRef.current) return;
      setRightPanelWidth(Math.min(640, Math.max(260, window.innerWidth - e.clientX)));
    };
    const onUp = () => { resizingRef.current = false; document.body.style.cursor = ''; document.body.style.userSelect = ''; };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
    return () => { window.removeEventListener('mousemove', onMove); window.removeEventListener('mouseup', onUp); };
  }, []);

  const handleBack = () => {
    if (historyIndex > 0) {
      const prevIdx = historyIndex - 1;
      setHistoryIndex(prevIdx);
      setActiveView(viewHistory[prevIdx]);
    }
  };

  const handleForward = () => {
    if (historyIndex < viewHistory.length - 1) {
      const nextIdx = historyIndex + 1;
      setHistoryIndex(nextIdx);
      setActiveView(viewHistory[nextIdx]);
    }
  };

  // Handle Prompt submission from Home -> opens AI Assistant Chat
  const handleHomeGenerate = (customPrompt) => {
    const query = (customPrompt ?? promptInput).trim();
    if (!query) return;
    const nowTime = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    const newAgentId = `msg-ai-${Date.now() + 1}`;
    const userMsg = { id: Date.now(), sender: 'user', text: query, sentAt: nowTime, inputTokens: '' };
    const aiReply = { id: newAgentId, sender: 'ai', sentAt: nowTime, modelUsed: selectedModel, outputTokens: '', realText: '', streaming: true, thinking: null, intro: '', sections: [] };
    setChatThreads((prev) => prev.map((th) => th.id === activeChatThreadId ? { ...th, updated: nowTime, messages: [...th.messages, userMsg, aiReply] } : th));
    setPromptInput('');
    navigateTo('ai-chat');
    api.chatStream(activeChatThreadId, [{ role: 'user', content: query }], undefined, undefined, selectedEffort).catch(() => {});
  };

  // Handle Chat message send inside AI Assistant — wired to the real ARH streaming backend
  const handleSendChat = (e) => {
    e?.preventDefault();
    if (!chatInput.trim()) return;
    const query = chatInput.trim();
    const nowTime = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    const newAgentId = `msg-ai-${Date.now() + 1}`;
    const userMsg = { id: Date.now(), sender: 'user', text: query, sentAt: nowTime, inputTokens: '' };
    const aiReply = { id: newAgentId, sender: 'ai', sentAt: nowTime, modelUsed: selectedModel, outputTokens: '', realText: '', streaming: true, thinking: null, intro: '', sections: [] };
    const history = (activeChatThread?.messages || [])
      .filter((m) => m.sender === 'user' || (m.sender === 'ai' && m.realText))
      .map((m) => ({ role: m.sender === 'user' ? 'user' : 'assistant', content: m.sender === 'user' ? m.text : m.realText }));
    history.push({ role: 'user', content: query });
    setChatThreads((prev) => prev.map((th) => th.id === activeChatThreadId ? { ...th, updated: nowTime, messages: [...th.messages, userMsg, aiReply] } : th));
    setChatInput('');
    api.chatStream(activeChatThreadId, history, undefined, undefined, selectedEffort).catch((err) => {
      setChatThreads((prev) => prev.map((th) => {
        if (th.id !== activeChatThreadId) return th;
        const msgs = [...th.messages];
        const m = msgs[msgs.length - 1];
        if (m && m.sender === 'ai') msgs[msgs.length - 1] = { ...m, streaming: false, realText: (m.realText || '') + `\n\n*Error: ${err}*` };
        return { ...th, messages: msgs };
      }));
    });
  };

  // Cycle Task Status on Click
  const cycleTaskStatus = (taskId) => {
    setTasks((prev) =>
      prev.map((t) => {
        if (t.id !== taskId) return t;
        const nextStatus =
          t.status === 'todo' ? 'inprogress' : t.status === 'inprogress' ? 'done' : 'todo';
        return {
          ...t,
          status: nextStatus,
          priority: nextStatus === 'done' ? 'Done' : t.priority === 'Done' ? 'Medium' : t.priority
        };
      })
    );
  };

  // Create new Artifact via Artifacts Chatbox or "Make something new" tile
  const handleCreateArtifact = (e, presetCategory = null, presetTitle = null) => {
    e?.preventDefault();
    const titleText = (presetTitle ?? artifactPrompt).trim();
    if (!titleText) return;
    const categoryLabel = presetCategory || 'Docs';
    const previewMap = {
      Docs: 'doc-blank',
      Slides: 'site-review',
      Sheets: 'sheet-grid',
      Design: 'wokspace-brand',
      Data: 'onespace-doc',
      Whiteboard: 'clickup-ui',
      'HubSpot Home': 'wokspace-brand',
    };
    const newArt = {
      id: `art-${Date.now()}`,
      title: titleText,
      category: categoryLabel,
      owner: 'Yours',
      updated: 'Just now',
      timestamp: 0,
      previewStyle: previewMap[categoryLabel] || 'doc-blank',
      summary: `AI-synthesized ${categoryLabel} artifact generated for "${titleText}" with structured insights and actionable steps.`
    };
    setArtifactsList((prev) => [newArt, ...prev]);
    setSelectedArtifact(newArt);
    setArtifactPage(1);
    if (!presetTitle) setArtifactPrompt('');
  };

  // Create new Scheduled Job via Scheduled Chatbox or Template
  const handleCreateSchedule = (customText, customCadence = 'Daily · 9:00 AM') => {
    const text = (customText ?? schedulePrompt).trim();
    if (!text) return;
    setScheduledJobs((prev) => [
      {
        id: `sch-${Date.now()}`,
        title: text,
        schedule: customCadence,
        source: 'Musaid AI Agent',
        status: 'Active',
        lastRun: 'Scheduled'
      },
      ...prev
    ]);
    if (!customText) setSchedulePrompt('');
  };

  const toggleScheduleStatus = (id) => {
    setScheduledJobs((prev) =>
      prev.map((job) =>
        job.id === id
          ? { ...job, status: job.status === 'Active' ? 'Paused' : 'Active' }
          : job
      )
    );
  };

  const togglePluginInstall = (id) => {
    setMarketplaceItems((prev) =>
      prev.map((item) =>
        item.id === id ? { ...item, installed: !item.installed } : item
      )
    );
  };

  const handleCreateCustomPlugin = (e) => {
    e.preventDefault();
    if (!customPluginName.trim()) return;
    const newItem = {
      id: `plg-${Date.now()}`,
      category: customPluginCategory,
      name: customPluginName.trim(),
      author: `By ${userProfile.name}`,
      desc: customPluginDesc.trim() || 'Custom MCP connector / skill configured for your workspace.',
      installed: true,
      popularity: 0,
      iconBg: 'bg-[#635BFF] text-white',
      iconText: customPluginName.trim()[0].toUpperCase(),
    };
    setMarketplaceItems((prev) => [newItem, ...prev]);
    setCustomPluginName('');
    setCustomPluginDesc('');
    setIsAddPluginModalOpen(false);
    setPluginPage(1);
  };

  // Personal Space & Folder Handlers
  const handleCreateSpace = (e) => {
    e.preventDefault();
    if (!newSpaceName.trim()) return;
    const id = `space-${Date.now()}`;
    const defaultFolderId = `fld-${Date.now() + 1}`;
    const colors = [
      'from-[#635BFF] to-[#7C69EF]',
      'from-amber-500 to-orange-600',
      'from-rose-500 to-pink-600',
      'from-emerald-500 to-teal-600'
    ];
    const pickedColor = colors[personalSpaces.length % colors.length];
    const newSpace = {
      id,
      name: newSpaceName.trim(),
      color: pickedColor,
      initial: newSpaceName.trim()[0].toUpperCase(),
      folders: [
        {
          id: defaultFolderId,
          name: 'General',
          items: []
        }
      ]
    };
    setPersonalSpaces((prev) => [...prev, newSpace]);
    setExpandedSpaces((prev) => ({ ...prev, [id]: true }));
    setActiveSpaceId(id);
    setActiveFolderId(defaultFolderId);
    setNewSpaceName('');
    setIsCreatingSpace(false);
    navigateTo('space-detail');
  };

  const handleCreateFolderInSpace = (e) => {
    e.preventDefault();
    if (!newFolderName.trim()) return;
    const newFldId = `fld-${Date.now()}`;
    setPersonalSpaces((prev) =>
      prev.map((sp) =>
        sp.id === activeSpaceId
          ? {
              ...sp,
              folders: [
                ...sp.folders,
                { id: newFldId, name: newFolderName.trim(), items: [] }
              ]
            }
          : sp
      )
    );
    setActiveFolderId(newFldId);
    setNewFolderName('');
    setIsAddingFolder(false);
  };

  const handleCreateSpaceItem = (e) => {
    e.preventDefault();
    if (!newItemTitle.trim()) return;
    const newItem = {
      id: `it-${Date.now()}`,
      title: newItemTitle.trim(),
      type: newItemType,
      updated: 'Just now'
    };
    setPersonalSpaces((prev) =>
      prev.map((sp) => {
        if (sp.id !== activeSpaceId) return sp;
        return {
          ...sp,
          folders: sp.folders.map((fld) =>
            fld.id === activeFolderId
              ? { ...fld, items: [newItem, ...fld.items] }
              : fld
          )
        };
      })
    );
    setNewItemTitle('');
  };

  // Create New Project handler
  const handleCreateProject = (e) => {
    e.preventDefault();
    if (!newProjectTitle.trim()) return;
    setProjects((prev) => [
      ...prev,
      {
        id: Date.now(),
        title: newProjectTitle.trim(),
        tasks: 4,
        members: 1,
        progress: 15,
        status: 'Active',
        color: 'bg-indigo-100 text-[#635BFF]',
        barColor: 'bg-[#635BFF]',
        icon: FolderKanban
      }
    ]);
    setNewProjectTitle('');
    setIsNewProjectModalOpen(false);
  };

  // Add Task in Tasks Kanban handler
  const handleAddTask = (e) => {
    e.preventDefault();
    if (!newTaskInput.trim()) return;
    setTasks((prev) => [
      { id: `t-${Date.now()}`, status: 'todo', title: newTaskInput.trim(), priority: 'Medium', date: 'Dec 8' },
      ...prev
    ]);
    setNewTaskInput('');
    setIsAddingTask(false);
  };

  // Sheets status toggle & add row
  const cycleSheetStatus = (rowId) => {
    const order = ['Applied', 'Interview', 'Shortlist'];
    setSheetRows((prev) =>
      prev.map((r) =>
        r.id === rowId
          ? { ...r, status: order[(order.indexOf(r.status) + 1) % order.length] }
          : r
      )
    );
  };

  const addSheetRow = () => {
    setSheetRows((prev) => [
      ...prev,
      {
        id: Date.now(),
        company: 'Emirates Group',
        role: 'AI Product Manager',
        location: 'Dubai',
        applyDate: 'Dec 01, 2026',
        status: 'Applied'
      }
    ]);
  };

  // Mock File Upload / New Folder in Files Explorer
  const handleAddMockFile = () => {
    setFilesList((prev) => [
      {
        id: Date.now(),
        name: `UAE_Market_Brief_${prev.length + 1}.pdf`,
        type: 'PDF',
        modified: 'Just now',
        size: '512 KB',
        iconColor: 'text-rose-500'
      },
      ...prev
    ]);
  };

  // Left Sidebar Navigation Items
  const navItems = [
    { id: 'home', label: 'Home', icon: Home },
    { id: 'search', label: 'Search', shortcut: '⌘K', icon: Search },
    { id: 'projects', label: 'Projects', icon: FolderKanban },
    { id: 'artifacts', label: 'Artifacts', icon: FileText },
    { id: 'scheduled', label: 'Scheduled', icon: Clock },
    { id: 'plugins', label: 'Plugins', icon: Puzzle },
  ];

  // Quick Showcase Switcher Pill
  const showcaseViews = [
    { id: 'home', label: 'Home' },
    { id: 'projects', label: 'Projects' },
    { id: 'artifacts', label: 'Artifacts' },
    { id: 'scheduled', label: 'Scheduled' },
    { id: 'plugins', label: 'Plugins' },
    { id: 'space-detail', label: 'Spaces' },
    { id: 'tasks', label: 'Tasks' },
    { id: 'sheets', label: 'Sheets' },
  ];

  const currentSpace =
    personalSpaces.find((s) => s.id === activeSpaceId) || personalSpaces[0];
  const currentFolder =
    currentSpace?.folders.find((f) => f.id === activeFolderId) ||
    currentSpace?.folders[0];

  // Unified Model, Effort & Approval Pill Bar
  const renderModelEffortApprovalBar = (menuPrefix) => {
    const models = ['Opus 5.5', 'Claude 3.5 Sonnet', 'Gemini 3 Flash', 'GPT-4o'];
    const efforts = ['Low', 'Medium', 'High', 'Max'];
    const approvals = ['Auto', 'Ask First', 'Manual'];

    return (
      <div className="relative w-full flex flex-wrap items-center justify-end gap-2 mt-2.5 z-20">
        {/* 1. Model Selector Pill */}
        <div className="relative">
          <button
            type="button"
            onClick={() =>
              setOpenControlMenu(openControlMenu === `${menuPrefix}-model` ? null : `${menuPrefix}-model`)
            }
            className="flex items-center gap-1.5 bg-white/90 hover:bg-white border border-indigo-100/90 shadow-2xs px-3 py-1.5 rounded-full text-xs font-medium text-slate-700 transition cursor-pointer"
          >
            <Sparkles className="w-3.5 h-3.5 text-[#635BFF]" />
            <span>{selectedModel}</span>
            <ChevronDown className="w-3 h-3 text-slate-400" />
          </button>

          {openControlMenu === `${menuPrefix}-model` && (
            <div className="absolute bottom-full mb-1.5 left-0 w-44 bg-white rounded-xl shadow-lg border border-indigo-100 py-1 z-30">
              {models.map((m) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => {
                    setSelectedModel(m);
                    setOpenControlMenu(null);
                  }}
                  className={`w-full flex items-center justify-between px-3 py-1.5 text-xs text-left hover:bg-indigo-50 transition ${
                    selectedModel === m ? 'font-bold text-[#635BFF] bg-indigo-50/60' : 'text-slate-700'
                  }`}
                >
                  <span>{m}</span>
                  {selectedModel === m && <Check className="w-3 h-3 text-[#635BFF]" />}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* 2. Effort Selector Pill */}
        <div className="relative">
          <button
            type="button"
            onClick={() =>
              setOpenControlMenu(openControlMenu === `${menuPrefix}-effort` ? null : `${menuPrefix}-effort`)
            }
            className="flex items-center gap-1.5 bg-white/90 hover:bg-white border border-indigo-100/90 shadow-2xs px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-700 transition cursor-pointer"
          >
            <span>{selectedEffort}</span>
            <ChevronDown className="w-3 h-3 text-slate-400" />
          </button>

          {openControlMenu === `${menuPrefix}-effort` && (
            <div className="absolute bottom-full mb-1.5 left-0 w-36 bg-white rounded-xl shadow-lg border border-indigo-100 py-1 z-30">
              <div className="px-3 py-1 text-[10px] font-bold uppercase tracking-wider text-slate-400">
                Reasoning Effort
              </div>
              {efforts.map((eff) => (
                <button
                  key={eff}
                  type="button"
                  onClick={() => {
                    setSelectedEffort(eff);
                    setOpenControlMenu(null);
                  }}
                  className={`w-full flex items-center justify-between px-3 py-1.5 text-xs text-left hover:bg-indigo-50 transition ${
                    selectedEffort === eff ? 'font-bold text-[#635BFF] bg-indigo-50/60' : 'text-slate-700'
                  }`}
                >
                  <span>{eff}</span>
                  {selectedEffort === eff && <Check className="w-3 h-3 text-[#635BFF]" />}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* 3. Approval Mode Pill */}
        <div className="relative">
          <button
            type="button"
            onClick={() =>
              setOpenControlMenu(openControlMenu === `${menuPrefix}-approval` ? null : `${menuPrefix}-approval`)
            }
            className="flex items-center gap-1.5 bg-white/90 hover:bg-white border border-indigo-100/90 shadow-2xs px-3.5 py-1.5 rounded-full text-xs font-medium text-slate-700 transition cursor-pointer"
          >
            <Zap className={`w-3.5 h-3.5 ${approvalMode === 'Auto' ? 'text-[#635BFF]' : 'text-amber-500'}`} />
            <span>{approvalMode}</span>
          </button>

          {openControlMenu === `${menuPrefix}-approval` && (
            <div className="absolute bottom-full mb-1.5 right-0 w-40 bg-white rounded-xl shadow-lg border border-indigo-100 py-1 z-30">
              <div className="px-3 py-1 text-[10px] font-bold uppercase tracking-wider text-slate-400">
                Action Approval
              </div>
              {approvals.map((app) => (
                <button
                  key={app}
                  type="button"
                  onClick={() => {
                    setApprovalMode(app);
                    setOpenControlMenu(null);
                  }}
                  className={`w-full flex items-center justify-between px-3 py-1.5 text-xs text-left hover:bg-indigo-50 transition ${
                    approvalMode === app ? 'font-bold text-[#635BFF] bg-indigo-50/60' : 'text-slate-700'
                  }`}
                >
                  <span>{app}</span>
                  {approvalMode === app && <Check className="w-3 h-3 text-[#635BFF]" />}
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    );
  };

  // Aggregated Global Search Results
  const q = globalSearchQuery.trim().toLowerCase();
  const globalResults = q
    ? [
        ...projects
          .filter((p) => p.title.toLowerCase().includes(q))
          .map((p) => ({ id: `p-${p.id}`, title: p.title, category: 'Project', view: 'projects' })),
        ...artifactsList
          .filter((a) => a.title.toLowerCase().includes(q) || a.summary.toLowerCase().includes(q))
          .map((a) => ({ id: a.id, title: a.title, category: 'Artifact', view: 'artifacts' })),
        ...tasks
          .filter((t) => t.title.toLowerCase().includes(q))
          .map((t) => ({ id: t.id, title: t.title, category: 'Task', view: 'tasks' })),
        ...sheetRows
          .filter((r) => r.company.toLowerCase().includes(q) || r.role.toLowerCase().includes(q))
          .map((r) => ({ id: `s-${r.id}`, title: `${r.company} — ${r.role}`, category: 'Sheet Row', view: 'sheets' })),
        ...scheduledJobs
          .filter((j) => j.title.toLowerCase().includes(q))
          .map((j) => ({ id: j.id, title: j.title, category: 'Scheduled Job', view: 'scheduled' })),
        ...marketplaceItems
          .filter((m) => m.name.toLowerCase().includes(q) || m.desc.toLowerCase().includes(q))
          .map((m) => ({ id: m.id, title: m.name, category: m.category, view: 'plugins' })),
        ...filesList
          .filter((f) => f.name.toLowerCase().includes(q))
          .map((f) => ({ id: `f-${f.id}`, title: f.name, category: 'File', view: 'files' })),
      ]
    : [];

  return (
    <div className="min-h-screen w-full bg-[#EEF0F8] text-slate-800 font-sans flex flex-col overflow-x-hidden select-none">
      {/* ==================== USER PROFILE EDIT MODAL ==================== */}
      {isProfileModalOpen && (
        <div
          onClick={() => setIsProfileModalOpen(false)}
          className="fixed inset-0 z-50 bg-slate-900/35 backdrop-blur-xs flex items-center justify-center p-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-md bg-white rounded-2xl shadow-2xl border border-indigo-100 overflow-hidden"
          >
            <div className="flex items-center justify-between px-5 py-4 border-b border-indigo-50 bg-[#FAF9FE]">
              <div className="flex items-center gap-2">
                <User className="w-4 h-4 text-[#635BFF]" />
                <h2 className="text-sm font-bold text-slate-900">Edit Personal Profile</h2>
              </div>
              <button
                onClick={() => setIsProfileModalOpen(false)}
                className="p-1 rounded-lg text-slate-400 hover:text-slate-600 hover:bg-indigo-50/60"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                setProfileSavedToast(true);
                setTimeout(() => {
                  setProfileSavedToast(false);
                  setIsProfileModalOpen(false);
                }, 900);
              }}
              className="p-5 space-y-4"
            >
              {/* Avatar Picker */}
              <div className="flex items-center gap-4">
                <div className="relative">
                  {userProfile.avatarImage ? (
                    <img
                      src={userProfile.avatarImage}
                      alt={userProfile.name}
                      className="w-16 h-16 rounded-full object-cover border-2 border-indigo-200 shadow-sm"
                    />
                  ) : (
                    <div
                      className={`w-16 h-16 rounded-full bg-gradient-to-br ${userProfile.avatarGradient} text-white flex items-center justify-center text-xl font-bold shadow-sm`}
                    >
                      {(userProfile.name || 'R')[0].toUpperCase()}
                    </div>
                  )}
                  <label
                    title="Upload Profile Picture"
                    className="absolute -bottom-1 -right-1 w-7 h-7 rounded-full bg-[#635BFF] hover:bg-indigo-600 text-white flex items-center justify-center shadow cursor-pointer transition"
                  >
                    <Camera className="w-3.5 h-3.5" />
                    <input
                      type="file"
                      accept="image/*"
                      className="hidden"
                      onChange={(e) => {
                        const file = e.target.files?.[0];
                        if (file) {
                          const reader = new FileReader();
                          reader.onload = () =>
                            setUserProfile((prev) => ({ ...prev, avatarImage: reader.result }));
                          reader.readAsDataURL(file);
                        }
                      }}
                    />
                  </label>
                </div>

                <div className="flex-1">
                  <p className="text-xs font-bold text-slate-800">Profile Picture</p>
                  <p className="text-[11px] text-slate-500 mb-2">
                    Upload a photo or pick a Musaid AI gradient
                  </p>
                  <div className="flex items-center gap-1.5">
                    {[
                      'from-[#635BFF] to-[#7C69EF]',
                      'from-amber-500 to-pink-500',
                      'from-emerald-500 to-teal-600',
                      'from-sky-500 to-indigo-600'
                    ].map((grad) => (
                      <button
                        key={grad}
                        type="button"
                        onClick={() =>
                          setUserProfile((prev) => ({ ...prev, avatarGradient: grad, avatarImage: '' }))
                        }
                        className={`w-5 h-5 rounded-full bg-gradient-to-br ${grad} ${
                          userProfile.avatarGradient === grad && !userProfile.avatarImage
                            ? 'ring-2 ring-offset-1 ring-[#635BFF]'
                            : 'opacity-75 hover:opacity-100'
                        }`}
                      />
                    ))}
                  </div>
                </div>
              </div>

              {/* Name */}
              <div>
                <label className="block text-[11px] font-semibold text-slate-600 mb-1">
                  Full Name
                </label>
                <input
                  type="text"
                  required
                  value={userProfile.name}
                  onChange={(e) => setUserProfile({ ...userProfile, name: e.target.value })}
                  className="w-full text-xs border border-indigo-100 rounded-xl px-3 py-2 text-slate-800 focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                />
              </div>

              {/* Mobile & Email */}
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <div>
                  <label className="block text-[11px] font-semibold text-slate-600 mb-1">
                    Mobile Number
                  </label>
                  <input
                    type="tel"
                    value={userProfile.mobile}
                    onChange={(e) => setUserProfile({ ...userProfile, mobile: e.target.value })}
                    className="w-full text-xs border border-indigo-100 rounded-xl px-3 py-2 text-slate-800 focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                  />
                </div>
                <div>
                  <label className="block text-[11px] font-semibold text-slate-600 mb-1">
                    Email Address
                  </label>
                  <input
                    type="email"
                    required
                    value={userProfile.email}
                    onChange={(e) => setUserProfile({ ...userProfile, email: e.target.value })}
                    className="w-full text-xs border border-indigo-100 rounded-xl px-3 py-2 text-slate-800 focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                  />
                </div>
              </div>

              {/* Bio */}
              <div>
                <label className="block text-[11px] font-semibold text-slate-600 mb-1">
                  Bio
                </label>
                <textarea
                  rows={3}
                  value={userProfile.bio}
                  onChange={(e) => setUserProfile({ ...userProfile, bio: e.target.value })}
                  placeholder="Tell Musaid AI a bit about your role and goals..."
                  className="w-full text-xs border border-indigo-100 rounded-xl px-3 py-2 text-slate-800 focus:outline-none focus:ring-2 focus:ring-[#635BFF] resize-none"
                />
              </div>

              <div className="flex items-center justify-between pt-2">
                {profileSavedToast ? (
                  <span className="inline-flex items-center gap-1 text-xs font-semibold text-emerald-600">
                    <CheckCircle2 className="w-3.5 h-3.5" /> Profile updated!
                  </span>
                ) : (
                  <span />
                )}
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setIsProfileModalOpen(false)}
                    className="px-3.5 py-2 rounded-xl text-xs font-medium text-slate-600 hover:bg-indigo-50/60"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    className="flex items-center gap-1.5 bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-4 py-2 rounded-xl shadow-sm shadow-indigo-500/20 transition cursor-pointer"
                  >
                    <Save className="w-3.5 h-3.5" />
                    <span>Save Profile</span>
                  </button>
                </div>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* ==================== GLOBAL SEARCH MODAL (⌘K) ==================== */}
      {isSearchOpen && (
        <div
          onClick={() => setIsSearchOpen(false)}
          className="fixed inset-0 z-50 bg-slate-900/35 backdrop-blur-xs flex items-start justify-center pt-16 px-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-xl bg-white rounded-2xl shadow-2xl border border-indigo-100 overflow-hidden"
          >
            <div className="flex items-center gap-3 px-4 py-3.5 border-b border-indigo-50 bg-[#FAF9FE]">
              <Search className="w-4 h-4 text-[#635BFF] shrink-0" />
              <input
                type="text"
                value={globalSearchQuery}
                onChange={(e) => setGlobalSearchQuery(e.target.value)}
                placeholder="Search across Projects, Artifacts, Tasks, Sheets, Scheduled & Plugins..."
                className="flex-1 text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none bg-transparent"
                autoFocus
              />
              <button
                onClick={() => setIsSearchOpen(false)}
                className="text-[11px] font-semibold text-slate-500 hover:text-slate-700 bg-white border border-indigo-100 px-2 py-0.5 rounded-lg"
              >
                ESC
              </button>
            </div>

            <div className="max-h-80 overflow-y-auto p-2">
              {!q ? (
                <div className="p-3 space-y-2">
                  <p className="text-[11px] font-bold uppercase tracking-wider text-slate-400 px-2">
                    Quick Jump
                  </p>
                  <div className="grid grid-cols-2 gap-1.5">
                    {[
                      { label: 'All Artifacts', view: 'artifacts', icon: FileText },
                      { label: 'Scheduled Jobs', view: 'scheduled', icon: Clock },
                      { label: 'Plugin Marketplace', view: 'plugins', icon: Puzzle },
                      { label: 'Personal Spaces', view: 'space-detail', icon: FolderKanban },
                      { label: 'Tasks Kanban', view: 'tasks', icon: CheckCircle2 },
                      { label: 'Career Sheets', view: 'sheets', icon: Table },
                    ].map((quick) => {
                      const QIcon = quick.icon;
                      return (
                        <button
                          key={quick.label}
                          onClick={() => {
                            navigateTo(quick.view);
                            setIsSearchOpen(false);
                          }}
                          className="flex items-center gap-2.5 px-3 py-2 rounded-xl text-xs font-medium text-slate-700 hover:bg-indigo-50 hover:text-[#635BFF] transition text-left"
                        >
                          <QIcon className="w-3.5 h-3.5 text-[#635BFF]" />
                          <span>{quick.label}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              ) : globalResults.length === 0 ? (
                <div className="py-10 text-center text-xs text-slate-400">
                  No matching content found for "{globalSearchQuery}"
                </div>
              ) : (
                <div className="space-y-1">
                  {globalResults.map((item) => (
                    <button
                      key={item.id}
                      onClick={() => {
                        navigateTo(item.view);
                        setIsSearchOpen(false);
                        setGlobalSearchQuery('');
                      }}
                      className="w-full flex items-center justify-between px-3 py-2.5 rounded-xl hover:bg-indigo-50/70 text-left transition group"
                    >
                      <span className="text-xs font-semibold text-slate-800 group-hover:text-[#635BFF]">
                        {item.title}
                      </span>
                      <span className="text-[10px] font-semibold px-2 py-0.5 rounded-full bg-indigo-50 text-[#635BFF]">
                        {item.category}
                      </span>
                    </button>
                  ))}
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Interactive Showcase View Switcher Bar */}
      <div className="bg-white/85 backdrop-blur-md border-b border-indigo-100/80 px-3 py-1.5 flex items-center justify-between gap-2 z-30">
        <div className="flex items-center gap-2">
          <button
            onClick={() => setIsMobileSidebarOpen(!isMobileSidebarOpen)}
            className="lg:hidden p-1.5 rounded-lg hover:bg-indigo-50 text-slate-600"
            aria-label="Toggle Menu"
          >
            <LayoutGrid className="w-4 h-4" />
          </button>
          <span className="text-[11px] font-semibold uppercase tracking-wider text-[#635BFF] bg-indigo-50 border border-indigo-100 px-2.5 py-0.5 rounded-full">
            Musaid AI · Your Coworker at your desk
          </span>
        </div>

        <div className="flex items-center gap-1 overflow-x-auto no-scrollbar py-0.5">
          {showcaseViews.map((sv) => (
            <button
              key={sv.id}
              onClick={() => navigateTo(sv.id)}
              className={`px-2.5 py-1 rounded-xl text-xs font-medium whitespace-nowrap transition-all ${
                activeView === sv.id
                  ? 'bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white shadow-sm shadow-indigo-500/20'
                  : 'text-slate-600 hover:bg-indigo-50/60 hover:text-[#635BFF]'
              }`}
            >
              {sv.label}
            </button>
          ))}
        </div>

        <button
          onClick={() => setIsRightSidebarOpen(!isRightSidebarOpen)}
          className="hidden md:flex items-center gap-1.5 text-xs font-medium text-slate-600 hover:text-[#635BFF] px-2.5 py-1 rounded-xl hover:bg-indigo-50/60 transition"
        >
          <Globe className="w-3.5 h-3.5" />
          <span>{isRightSidebarOpen ? 'Hide Browser' : 'Show Browser'}</span>
        </button>
      </div>

      {/* Main 3-Pane Application Shell */}
      <div className="flex-1 flex relative overflow-hidden">
        {/* Mobile Backdrop */}
        {isMobileSidebarOpen && (
          <div
            onClick={() => setIsMobileSidebarOpen(false)}
            className="fixed inset-0 bg-slate-900/25 backdrop-blur-xs z-30 lg:hidden"
          />
        )}

        {/* ==================== LEFT SIDEBAR ==================== */}
        <aside
          className={`fixed lg:static inset-y-0 left-0 z-40 ${isSidebarCollapsed ? 'w-14' : 'w-56'} bg-[#F8F9FC] border-r border-indigo-100/80 flex flex-col justify-between p-3 transition-all duration-200 ${
            isMobileSidebarOpen ? 'translate-x-0' : '-translate-x-full lg:translate-x-0'
          }`}
        >
          <div>
            {/* Brand Header */}
            <div className="flex items-center justify-between px-2 py-2 mb-3">
              <button
                onClick={() => navigateTo('home')}
                className="flex items-center gap-2.5 text-left group"
              >
                <WokSpaceLogo className="w-7 h-6 transition-transform group-hover:scale-105" />
                {!isSidebarCollapsed && (
                  <div>
                    <span className="font-bold text-base tracking-tight text-slate-900 block leading-none">
                      Musaid AI
                    </span>
                    <span className="text-[10px] font-medium text-slate-400">
                      Your Coworker
                    </span>
                  </div>
                )}
              </button>
              {!isSidebarCollapsed && (
                <button
                  onClick={() => setIsSidebarCollapsed(true)}
                  className="p-1 text-slate-400 hover:text-[#635BFF] rounded-md"
                  title="Collapse navigation"
                >
                  <ChevronLeft className="w-4 h-4" />
                </button>
              )}
            </div>

            {/* Primary Navigation */}
            <nav className="space-y-1">
              {navItems.map((item) => {
                const Icon = item.icon;
                const isActive =
                  item.id !== 'search' &&
                  (activeView === item.id ||
                    (item.id === 'home' && activeView === 'ai-chat'));
                return (
                  <button
                    key={item.id}
                    onClick={() => {
                      if (item.id === 'search') {
                        setIsSearchOpen(true);
                      } else {
                        navigateTo(item.id);
                      }
                    }}
                    className={`w-full flex items-center justify-between px-3 py-2 rounded-xl text-[13px] font-medium transition-all ${
                      isActive
                        ? 'bg-gradient-to-r from-[#635BFF] to-[#7C69EF] text-white shadow-sm shadow-indigo-500/25'
                        : 'text-slate-600 hover:bg-indigo-50/70 hover:text-[#635BFF]'
                    }`}
                  >
                    <span className="flex items-center gap-2.5">
                      <Icon className={`w-4 h-4 ${isActive ? 'text-white' : 'text-slate-500'}`} />
                      {!isSidebarCollapsed && <span>{item.label}</span>}
                    </span>
                    {!isSidebarCollapsed && item.shortcut && (
                      <span
                        className={`text-[10px] px-1.5 py-0.5 rounded ${
                          isActive
                            ? 'bg-white/20 text-white'
                            : 'text-slate-400 font-semibold'
                        }`}
                      >
                        {item.shortcut}
                      </span>
                    )}
                  </button>
                );
              })}
            </nav>

            {/* Workspace Section */}
            <div className={`mt-5 pt-4 border-t border-indigo-100/70 ${isSidebarCollapsed ? 'hidden' : ''}`}>
              <div className="px-2.5 flex items-center justify-between text-[11px] font-semibold text-slate-400 mb-1.5">
                <span>Workspace</span>
                <span className="text-[9px] font-bold uppercase tracking-wider bg-indigo-50 text-[#635BFF] border border-indigo-100 px-1.5 py-0.5 rounded-full">
                  Coming Soon
                </span>
              </div>
              <div className="w-full flex items-center justify-between px-2.5 py-2 rounded-xl text-[13px] font-medium text-slate-500 bg-white/70 border border-indigo-100/60 cursor-default">
                <span className="flex items-center gap-2">
                  <span className="w-4 h-4 rounded-full bg-gradient-to-tr from-[#FF8A00] to-[#FF2E93] flex items-center justify-center text-[9px] text-white font-bold opacity-85">
                    D
                  </span>
                  <span>Dubai Team</span>
                </span>
              </div>
            </div>

            {/* Personal Spaces Section */}
            <div className={`mt-4 pt-3 border-t border-indigo-100/70 ${isSidebarCollapsed ? 'hidden' : ''}`}>
              <div className="px-2.5 flex items-center justify-between text-[11px] font-semibold text-slate-400 mb-1.5">
                <span>Personal</span>
                <button
                  onClick={() => setIsCreatingSpace(!isCreatingSpace)}
                  className="p-0.5 rounded hover:bg-indigo-50 text-slate-500 hover:text-[#635BFF] transition cursor-pointer"
                  title="Create New Space"
                >
                  <Plus className="w-3.5 h-3.5" />
                </button>
              </div>

              {isCreatingSpace && (
                <form onSubmit={handleCreateSpace} className="px-1.5 mb-2 flex gap-1">
                  <input
                    type="text"
                    value={newSpaceName}
                    onChange={(e) => setNewSpaceName(e.target.value)}
                    placeholder="New Space name..."
                    className="w-full text-[11px] bg-white border border-indigo-200 rounded-lg px-2 py-1 focus:outline-none"
                    autoFocus
                  />
                  <button
                    type="submit"
                    className="bg-[#635BFF] text-white text-[10px] font-semibold px-2 rounded-lg"
                  >
                    Add
                  </button>
                </form>
              )}

              <div className="space-y-1 max-h-40 overflow-y-auto pr-0.5">
                {personalSpaces.map((sp) => {
                  const isExpanded = !!expandedSpaces[sp.id];
                  const isSelectedSpace = activeView === 'space-detail' && activeSpaceId === sp.id;
                  return (
                    <div key={sp.id}>
                      <div
                        className={`flex items-center justify-between px-2 py-1.5 rounded-xl text-[13px] font-medium transition cursor-pointer ${
                          isSelectedSpace
                            ? 'bg-indigo-50 text-[#635BFF] font-semibold'
                            : 'text-slate-700 hover:bg-indigo-50/50'
                        }`}
                      >
                        <button
                          onClick={() => {
                            setActiveSpaceId(sp.id);
                            if (sp.folders[0]) setActiveFolderId(sp.folders[0].id);
                            navigateTo('space-detail');
                          }}
                          className="flex items-center gap-2 flex-1 text-left truncate"
                        >
                          <span
                            className={`w-4 h-4 rounded-md bg-gradient-to-tr ${sp.color} flex items-center justify-center text-[9px] text-white font-bold shrink-0`}
                          >
                            {sp.initial}
                          </span>
                          <span className="truncate">{sp.name}</span>
                        </button>
                        <button
                          onClick={() =>
                            setExpandedSpaces((prev) => ({ ...prev, [sp.id]: !prev[sp.id] }))
                          }
                          className="p-0.5 text-slate-400 hover:text-slate-600"
                        >
                          {isExpanded ? (
                            <ChevronDown className="w-3 h-3" />
                          ) : (
                            <ChevronRight className="w-3 h-3" />
                          )}
                        </button>
                      </div>

                      {isExpanded && (
                        <div className="pl-5 pr-1 py-0.5 space-y-0.5">
                          {sp.folders.map((fld) => {
                            const isFldActive =
                              activeView === 'space-detail' &&
                              activeSpaceId === sp.id &&
                              activeFolderId === fld.id;
                            return (
                              <button
                                key={fld.id}
                                onClick={() => {
                                  setActiveSpaceId(sp.id);
                                  setActiveFolderId(fld.id);
                                  navigateTo('space-detail');
                                }}
                                className={`w-full flex items-center justify-between px-2 py-1 rounded-lg text-[11px] transition ${
                                  isFldActive
                                    ? 'bg-indigo-100/80 text-[#635BFF] font-semibold'
                                    : 'text-slate-500 hover:bg-indigo-50/50 hover:text-slate-800'
                                }`}
                              >
                                <span className="flex items-center gap-1.5 truncate">
                                  <Folder className="w-3 h-3 text-amber-500 shrink-0" />
                                  <span className="truncate">{fld.name}</span>
                                </span>
                                <span className="text-[9px] text-slate-400">{fld.items.length}</span>
                              </button>
                            );
                          })}
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>

            {/* Recent Chats Section */}
            <div className={`mt-4 pt-3 border-t border-indigo-100/70 ${isSidebarCollapsed ? 'hidden' : ''}`}>
              <div className="px-2.5 flex items-center justify-between text-[11px] font-semibold text-slate-400 mb-1.5">
                <span>Recent Chats</span>
                <span className="text-[9px] font-bold bg-indigo-50 text-[#635BFF] border border-indigo-100 px-1.5 py-0.5 rounded-full">
                  Agentic
                </span>
              </div>
              <div className="space-y-1">
                {chatThreads.map((thread) => {
                  const isThreadActive =
                    activeView === 'ai-chat' && activeChatThreadId === thread.id;
                  return (
                    <button
                      key={thread.id}
                      onClick={() => {
                        setActiveChatThreadId(thread.id);
                        navigateTo('ai-chat');
                      }}
                      className={`w-full flex items-start gap-2 px-2.5 py-2 rounded-xl text-left transition cursor-pointer ${
                        isThreadActive
                          ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/70'
                          : 'text-slate-600 hover:bg-indigo-50/50'
                      }`}
                    >
                      <MessageSquare
                        className={`w-3.5 h-3.5 mt-0.5 shrink-0 ${
                          isThreadActive ? 'text-[#635BFF]' : 'text-slate-400'
                        }`}
                      />
                      <div className="min-w-0 flex-1">
                        <p className="text-xs font-semibold truncate text-slate-800">
                          {thread.title}
                        </p>
                        <p className="text-[10px] text-slate-400 truncate">
                          {thread.subtitle} · {thread.updated}
                        </p>
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
          </div>

          {/* Bottom Settings & User Profile */}
          <div className="pt-3 border-t border-indigo-100/70 space-y-1.5">
            <button
              onClick={() => navigateTo('settings')}
              className={`w-full flex items-center gap-2.5 px-2.5 py-2 rounded-xl text-[13px] font-medium transition ${
                activeView === 'settings'
                  ? 'bg-gradient-to-r from-[#635BFF] to-[#7C69EF] text-white shadow-sm shadow-indigo-500/25'
                  : 'text-slate-600 hover:bg-indigo-50/70 hover:text-[#635BFF]'
              }`}
            >
              <Settings className={`w-4 h-4 ${activeView === 'settings' ? 'text-white' : 'text-slate-500'}`} />
              <span>Settings</span>
            </button>

            <div
              onClick={() => setIsProfileModalOpen(true)}
              title="Click to edit personal profile"
              className="flex items-center justify-between px-2 py-1.5 rounded-xl hover:bg-indigo-50/70 cursor-pointer transition"
            >
              <div className="flex items-center gap-2 min-w-0">
                {userProfile.avatarImage ? (
                  <img
                    src={userProfile.avatarImage}
                    alt={userProfile.name}
                    className="w-7 h-7 rounded-full object-cover shadow-xs shrink-0"
                  />
                ) : (
                  <div
                    className={`w-7 h-7 rounded-full bg-gradient-to-br ${userProfile.avatarGradient} text-white flex items-center justify-center text-xs font-bold shadow-xs shrink-0`}
                  >
                    {(userProfile.name || 'R')[0].toUpperCase()}
                  </div>
                )}
                <span className="text-[13px] font-semibold text-slate-800 truncate">
                  {userProfile.name}
                </span>
                <ChevronDown className="w-3.5 h-3.5 text-slate-400 shrink-0" />
              </div>
              <div className="w-2 h-2 rounded-full bg-emerald-500 shrink-0" title="Online" />
            </div>
          </div>
        </aside>

        {/* ==================== CENTER WORKSPACE PANE ==================== */}
        <main className="flex-1 flex flex-col min-w-0 bg-white overflow-y-auto">
          {/* VIEW: SETTINGS */}
          {activeView === 'settings' && (
            <div className="flex-1 p-5 sm:p-6 overflow-y-auto" style={UNIFIED_CANVAS_BG}>
              <div className="flex flex-wrap items-center justify-between gap-3 mb-5">
                <div className="flex items-center gap-2.5">
                  <button
                    onClick={handleBack}
                    className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                  >
                    <ArrowRight className="w-4 h-4 rotate-180" />
                  </button>
                  <div>
                    <h1 className="text-lg font-bold text-slate-900">Settings</h1>
                    <p className="text-xs text-slate-500">
                      Manage LLM providers, token observability, OpenTelemetry, and Core harness files
                    </p>
                  </div>
                </div>

                <button
                  onClick={() => setIsProfileModalOpen(true)}
                  className="flex items-center gap-2 bg-white/90 hover:bg-white border border-indigo-100 px-3.5 py-2 rounded-xl text-xs font-semibold text-slate-700 shadow-2xs transition cursor-pointer"
                >
                  <User className="w-3.5 h-3.5 text-[#635BFF]" />
                  <span>Edit Profile ({userProfile.name})</span>
                </button>
              </div>

              {/* Settings Sub-Navigation Tabs */}
              <div className="inline-flex flex-wrap items-center gap-1.5 bg-white/85 backdrop-blur-md p-1.5 rounded-2xl shadow-xs border border-white mb-6">
                {[
                  { id: 'providers', label: 'LLM Providers (OAuth & API)', icon: Key },
                  { id: 'observability', label: 'Usage & Observability (OTel)', icon: Activity },
                  { id: 'core', label: 'Core (Harness Markdown)', icon: Terminal },
                ].map((tab) => {
                  const TIcon = tab.icon;
                  const active = settingsTab === tab.id;
                  return (
                    <button
                      key={tab.id}
                      onClick={() => setSettingsTab(tab.id)}
                      className={`flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-xs font-medium transition cursor-pointer ${
                        active
                          ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80 font-semibold shadow-2xs'
                          : 'text-slate-600 hover:bg-slate-100/70'
                      }`}
                    >
                      <TIcon className="w-3.5 h-3.5" />
                      <span>{tab.label}</span>
                    </button>
                  );
                })}
              </div>

              {/* TAB 1: LLM PROVIDERS */}
              {settingsTab === 'providers' && (
                <div className="space-y-4 max-w-4xl">
                  <div className="bg-white/90 backdrop-blur-sm border border-indigo-100 rounded-2xl p-3.5 flex items-center justify-between gap-3 shadow-2xs">
                    <div className="flex items-center gap-2.5">
                      <ShieldCheck className="w-5 h-5 text-[#635BFF] shrink-0" />
                      <p className="text-xs text-slate-700">
                        Connect your preferred frontier models via <span className="font-semibold">1-click OAuth</span> or bring your own <span className="font-semibold">API Keys</span>. Credentials are encrypted locally.
                      </p>
                    </div>
                  </div>

                  <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                    {llmProviders.map((prov) => (
                      <div
                        key={prov.id}
                        className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs flex flex-col justify-between gap-3"
                      >
                        <div>
                          <div className="flex items-center justify-between gap-2 mb-1.5">
                            <h3 className="text-sm font-bold text-slate-900">{prov.name}</h3>
                            <span
                              className={`text-[10px] font-bold px-2.5 py-0.5 rounded-full ${
                                prov.connected
                                  ? 'bg-emerald-50 text-emerald-700 border border-emerald-200/80'
                                  : 'bg-slate-100 text-slate-500'
                              }`}
                            >
                              {prov.connected ? 'Connected' : 'Disconnected'}
                            </span>
                          </div>
                          <p className="text-[11px] text-slate-500 mb-3">{prov.statusText}</p>

                          <div className="flex items-center gap-1.5 mb-3">
                            {['OAuth', 'API Key'].map((mode) => (
                              <button
                                key={mode}
                                onClick={() =>
                                  setLlmProviders((prev) =>
                                    prev.map((p) => (p.id === prov.id ? { ...p, authType: mode } : p))
                                  )
                                }
                                className={`px-2.5 py-1 rounded-xl text-[11px] font-semibold transition cursor-pointer ${
                                  prov.authType === mode
                                    ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200'
                                    : 'bg-slate-50 text-slate-500 hover:bg-slate-100'
                                }`}
                              >
                                {mode}
                              </button>
                            ))}
                          </div>

                          {prov.authType === 'API Key' && editingProviderId === prov.id && (
                            <div className="flex gap-1.5 mb-2">
                              <input
                                type="password"
                                value={tempApiKey}
                                onChange={(e) => setTempApiKey(e.target.value)}
                                placeholder="Paste API key (sk-...)"
                                className="flex-1 text-xs border border-indigo-100 rounded-xl px-2.5 py-1.5 focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                              />
                              <button
                                onClick={() => {
                                  if (!tempApiKey.trim()) return;
                                  setLlmProviders((prev) =>
                                    prev.map((p) =>
                                      p.id === prov.id
                                        ? {
                                            ...p,
                                            connected: true,
                                            apiKey: `${tempApiKey.slice(0, 6)}••••••••`,
                                            statusText: 'API Key Saved & Verified'
                                          }
                                        : p
                                    )
                                  );
                                  setEditingProviderId(null);
                                  setTempApiKey('');
                                }}
                                className="bg-[#635BFF] text-white text-xs font-semibold px-3 py-1.5 rounded-xl"
                              >
                                Save
                              </button>
                            </div>
                          )}
                        </div>

                        <div className="flex items-center justify-between pt-2 border-t border-indigo-50">
                          <span className="text-[11px] font-mono text-slate-400">
                            {prov.authType === 'API Key' && prov.apiKey ? prov.apiKey : prov.authType}
                          </span>

                          {prov.authType === 'OAuth' ? (
                            <button
                              onClick={() =>
                                setLlmProviders((prev) =>
                                  prev.map((p) =>
                                    p.id === prov.id
                                      ? {
                                          ...p,
                                          connected: !p.connected,
                                          statusText: !p.connected
                                            ? `Connected via OAuth (${userProfile.email})`
                                            : 'OAuth session disconnected'
                                        }
                                      : p
                                  )
                                )
                              }
                              className={`px-3.5 py-1.5 rounded-xl text-xs font-semibold transition cursor-pointer ${
                                prov.connected
                                  ? 'bg-slate-100 hover:bg-rose-50 hover:text-rose-600 text-slate-700'
                                  : 'bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white shadow-xs'
                              }`}
                            >
                              {prov.connected ? 'Disconnect OAuth' : 'Connect with OAuth'}
                            </button>
                          ) : (
                            <button
                              onClick={() => {
                                setEditingProviderId(editingProviderId === prov.id ? null : prov.id);
                                setTempApiKey('');
                              }}
                              className="px-3.5 py-1.5 rounded-xl text-xs font-semibold bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white shadow-xs transition cursor-pointer"
                            >
                              {prov.connected ? 'Update API Key' : 'Add API Key'}
                            </button>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* TAB 2: USAGE & OBSERVABILITY */}
              {settingsTab === 'observability' && (() => {
                const metricsByRange = {
                  Day: {
                    tokens: '142.8K',
                    credits: '$1.84',
                    artifacts: 6,
                    latency: '680 ms',
                    bars: [25, 40, 65, 50, 85, 70, 90],
                    labels: ['9am', '11am', '1pm', '3pm', '5pm', '7pm', '9pm']
                  },
                  Week: {
                    tokens: '1.28M',
                    credits: '$14.60',
                    artifacts: 28,
                    latency: '740 ms',
                    bars: [45, 70, 60, 85, 95, 65, 80],
                    labels: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']
                  },
                  Month: {
                    tokens: '5.64M',
                    credits: '$58.20',
                    artifacts: 114,
                    latency: '715 ms',
                    bars: [55, 68, 82, 94],
                    labels: ['Week 1', 'Week 2', 'Week 3', 'Week 4']
                  }
                }[obsTimeframe];

                return (
                  <div className="space-y-5 max-w-5xl">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div className="inline-flex items-center bg-white/85 backdrop-blur-md border border-white rounded-2xl p-1 shadow-2xs">
                        {['Day', 'Week', 'Month'].map((tf) => (
                          <button
                            key={tf}
                            onClick={() => setObsTimeframe(tf)}
                            className={`px-3.5 py-1 rounded-xl text-xs font-semibold transition cursor-pointer ${
                              obsTimeframe === tf
                                ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80 shadow-2xs'
                                : 'text-slate-600 hover:bg-slate-100/70'
                            }`}
                          >
                            {tf}
                          </button>
                        ))}
                      </div>

                      <div className="flex items-center gap-2 bg-white/90 border border-indigo-100 px-3.5 py-1.5 rounded-xl shadow-2xs">
                        <span className="w-2 h-2 rounded-full bg-emerald-500 animate-pulse" />
                        <span className="text-xs font-semibold text-slate-700">
                          OTel Collector: {otelExportEnabled ? 'Streaming' : 'Paused'}
                        </span>
                        <button
                          onClick={() => setOtelExportEnabled(!otelExportEnabled)}
                          className="text-[11px] font-bold text-[#635BFF] hover:underline ml-1 cursor-pointer"
                        >
                          {otelExportEnabled ? 'Pause' : 'Enable'}
                        </button>
                      </div>
                    </div>

                    <div className="grid grid-cols-2 lg:grid-cols-4 gap-3.5">
                      {[
                        { label: `Tokens Used (${obsTimeframe})`, value: metricsByRange.tokens, sub: 'Input 68% · Output 32%' },
                        { label: `Credits Consumed (${obsTimeframe})`, value: metricsByRange.credits, sub: 'Remaining balance: $85.40' },
                        { label: `Artifacts Generated`, value: metricsByRange.artifacts, sub: 'Reports, Sheets & Apps' },
                        { label: 'Avg P95 Latency', value: metricsByRange.latency, sub: '99.94% trace success' },
                      ].map((kpi) => (
                        <div key={kpi.label} className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs">
                          <p className="text-[11px] font-medium text-slate-500 mb-1">{kpi.label}</p>
                          <p className="text-xl font-bold text-slate-900">{kpi.value}</p>
                          <p className="text-[10px] text-[#635BFF] font-medium mt-1">{kpi.sub}</p>
                        </div>
                      ))}
                    </div>

                    <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">
                      <div className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs flex flex-col justify-between">
                        <div className="flex items-center justify-between mb-3">
                          <h3 className="text-xs font-bold text-slate-900">
                            Token Volume ({obsTimeframe})
                          </h3>
                          <span className="text-[10px] font-semibold text-[#635BFF] bg-indigo-50 px-2 py-0.5 rounded-full">OTel Metric</span>
                        </div>
                        <div className="flex items-end gap-2.5 h-32 pt-4 px-2">
                          {metricsByRange.bars.map((val, idx) => (
                            <div key={idx} className="flex-1 flex flex-col items-center gap-1.5 h-full justify-end">
                              <div
                                className="w-full bg-gradient-to-t from-[#635BFF] to-[#7C69EF] rounded-t-md transition-all duration-300"
                                style={{ height: `${val}%` }}
                              />
                              <span className="text-[10px] text-slate-400 font-medium">
                                {metricsByRange.labels[idx]}
                              </span>
                            </div>
                          ))}
                        </div>
                      </div>

                      <div className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs space-y-3">
                        <h3 className="text-xs font-bold text-slate-900">Models Used</h3>
                        {[
                          { name: 'Opus 5.5', pct: 54, tokens: '691K tok', color: 'bg-[#635BFF]' },
                          { name: 'Gemini 3 Flash', pct: 28, tokens: '358K tok', color: 'bg-sky-500' },
                          { name: 'Claude 3.5 Sonnet', pct: 12, tokens: '154K tok', color: 'bg-[#7C69EF]' },
                          { name: 'GPT-4o', pct: 6, tokens: '77K tok', color: 'bg-emerald-500' },
                        ].map((m) => (
                          <div key={m.name} className="space-y-1">
                            <div className="flex justify-between text-[11px]">
                              <span className="font-semibold text-slate-700">{m.name}</span>
                              <span className="text-slate-400">{m.tokens} ({m.pct}%)</span>
                            </div>
                            <div className="h-1.5 bg-indigo-50 rounded-full overflow-hidden">
                              <div className={`h-full ${m.color} rounded-full`} style={{ width: `${m.pct}%` }} />
                            </div>
                          </div>
                        ))}
                      </div>

                      <div className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs space-y-3">
                        <h3 className="text-xs font-bold text-slate-900">Usage by Task Type</h3>
                        {[
                          { task: 'Artifact Generation', pct: 42, color: 'bg-pink-500' },
                          { task: 'Ask Anything & Research', pct: 31, color: 'bg-[#635BFF]' },
                          { task: 'Browser Copilot & Autofill', pct: 17, color: 'bg-amber-500' },
                          { task: 'Scheduled Automations', pct: 10, color: 'bg-emerald-500' },
                        ].map((t) => (
                          <div key={t.task} className="space-y-1">
                            <div className="flex justify-between text-[11px]">
                              <span className="font-semibold text-slate-700">{t.task}</span>
                              <span className="text-slate-400">{t.pct}%</span>
                            </div>
                            <div className="h-1.5 bg-indigo-50 rounded-full overflow-hidden">
                              <div className={`h-full ${t.color} rounded-full`} style={{ width: `${t.pct}%` }} />
                            </div>
                          </div>
                        ))}
                      </div>
                    </div>

                    <div className="bg-slate-900 text-slate-200 rounded-2xl p-4 border border-slate-800 shadow-sm">
                      <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                        <div className="flex items-center gap-2">
                          <Terminal className="w-4 h-4 text-emerald-400" />
                          <h3 className="text-xs font-bold text-white">
                            OpenTelemetry (OTel) Basic Telemetry Stream
                          </h3>
                        </div>
                        <span className="text-[10px] font-mono text-slate-400">
                          service.name=musaid-ai-harness · otlp/http:4318
                        </span>
                      </div>

                      <div className="overflow-x-auto">
                        <table className="w-full text-left text-[11px] font-mono">
                          <thead>
                            <tr className="text-slate-400 border-b border-slate-800">
                              <th className="py-1.5 pr-3">Trace ID</th>
                              <th className="py-1.5 pr-3">Span Operation</th>
                              <th className="py-1.5 pr-3">Model</th>
                              <th className="py-1.5 pr-3">Tokens</th>
                              <th className="py-1.5 pr-3">Duration</th>
                              <th className="py-1.5">Status</th>
                            </tr>
                          </thead>
                          <tbody className="divide-y divide-slate-800/80">
                            {[
                              { id: 'tr_9f82a1c', op: 'artifact.generate.report', model: 'opus-5.5', tok: '4,120', dur: '820ms', status: 'OK' },
                              { id: 'tr_7c41b0e', op: 'browser.linkedin.extract', model: 'gemini-3-flash', tok: '1,490', dur: '410ms', status: 'OK' },
                              { id: 'tr_3e19d8f', op: 'schedule.daily_jobs.run', model: 'claude-3.5-sonnet', tok: '2,840', dur: '690ms', status: 'OK' },
                              { id: 'tr_1a05c4b', op: 'harness.memory.sync', model: 'opus-5.5', tok: '610', dur: '295ms', status: 'OK' },
                            ].map((span) => (
                              <tr key={span.id} className="hover:bg-slate-800/40">
                                <td className="py-2 pr-3 text-indigo-400">{span.id}</td>
                                <td className="py-2 pr-3 text-slate-200">{span.op}</td>
                                <td className="py-2 pr-3 text-amber-300">{span.model}</td>
                                <td className="py-2 pr-3 text-slate-300">{span.tok}</td>
                                <td className="py-2 pr-3 text-slate-400">{span.dur}</td>
                                <td className="py-2">
                                  <span className="px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-400 text-[10px]">
                                    {span.status}
                                  </span>
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    </div>
                  </div>
                );
              })()}

              {/* TAB 3: CORE HARNESS MARKDOWN */}
              {settingsTab === 'core' && (
                <div className="max-w-4xl space-y-4">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div className="inline-flex flex-wrap items-center gap-1.5 bg-white/85 backdrop-blur-md p-1.5 rounded-2xl shadow-2xs border border-white">
                      {['user.md', 'soul.md', 'memory.md', 'agent.md'].map((fileName) => {
                        const active = activeCoreFile === fileName;
                        return (
                          <button
                            key={fileName}
                            onClick={() => setActiveCoreFile(fileName)}
                            className={`flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-xs font-mono font-semibold transition cursor-pointer ${
                              active
                                ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80 shadow-2xs'
                                : 'text-slate-600 hover:bg-slate-100/70'
                            }`}
                          >
                            <FileText className="w-3.5 h-3.5 text-[#635BFF]" />
                            <span>{fileName}</span>
                          </button>
                        );
                      })}
                    </div>

                    <button
                      onClick={() => {
                        setCoreSavedNotice(true);
                        setTimeout(() => setCoreSavedNotice(false), 1800);
                      }}
                      className="flex items-center gap-1.5 bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-4 py-2 rounded-xl shadow-sm shadow-indigo-500/20 transition cursor-pointer"
                    >
                      <Save className="w-3.5 h-3.5" />
                      <span>{coreSavedNotice ? 'Saved to Harness!' : `Save ${activeCoreFile}`}</span>
                    </button>
                  </div>

                  <div className="bg-white/95 rounded-2xl border border-indigo-100/80 shadow-xs overflow-hidden">
                    <div className="px-4 py-2.5 bg-indigo-50/40 border-b border-indigo-100/70 flex items-center justify-between">
                      <span className="text-xs font-mono font-bold text-slate-700">
                        ~/.musaid/core/{activeCoreFile}
                      </span>
                      <span className="text-[11px] text-slate-400">
                        Personalizes agent harness behavior & memory
                      </span>
                    </div>
                    <textarea
                      rows={13}
                      value={coreFiles[activeCoreFile]}
                      onChange={(e) =>
                        setCoreFiles((prev) => ({
                          ...prev,
                          [activeCoreFile]: e.target.value
                        }))
                      }
                      className="w-full p-4 font-mono text-xs text-slate-800 leading-relaxed focus:outline-none bg-white resize-y"
                    />
                  </div>
                </div>
              )}
            </div>
          )}

          {/* VIEW 1: HOME AI DASHBOARD */}
          {activeView === 'home' && (
            <div
              className="flex-1 flex flex-col justify-between p-4 sm:p-6 relative overflow-hidden"
              style={UNIFIED_CANVAS_BG}
            >
              {/* Top Navigation & Global Search Bar */}
              <div className="flex items-center justify-between gap-3 z-10">
                <div className="flex items-center gap-1">
                  <button
                    onClick={() => setIsSidebarCollapsed(!isSidebarCollapsed)}
                    className="p-1.5 rounded-lg hover:bg-white/80 text-slate-500 transition"
                    title={isSidebarCollapsed ? 'Expand navigation' : 'Collapse navigation'}
                  >
                    <LayoutGrid className="w-4 h-4" />
                  </button>
                </div>

                <div className="flex-1 max-w-md">
                  <div className="relative">
                    <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
                    <input
                      type="text"
                      readOnly
                      onClick={() => setIsSearchOpen(true)}
                      placeholder="Search anything... (⌘K)"
                      className="w-full bg-white/85 backdrop-blur-md border border-white rounded-full pl-9 pr-4 py-1.5 text-xs text-slate-700 placeholder:text-slate-400 shadow-xs focus:outline-none cursor-pointer"
                    />
                  </div>
                </div>

                <div className="flex items-center gap-1.5 text-slate-500">
                  <button
                    onClick={() => setIsNotificationsOpen((prev) => !prev)}
                    className={`p-1.5 rounded-full transition relative cursor-pointer ${
                      isNotificationsOpen
                        ? 'bg-indigo-100 text-[#635BFF]'
                        : 'hover:bg-white/80 text-slate-500'
                    }`}
                    title="Agent Notifications & Alerts"
                  >
                    <Bell className="w-4 h-4" />
                    {unreadNotificationsCount > 0 && (
                      <span className="min-w-[15px] h-[15px] px-1 rounded-full bg-rose-500 text-white text-[9px] font-bold flex items-center justify-center absolute -top-0.5 -right-0.5 shadow-2xs">
                        {unreadNotificationsCount}
                      </span>
                    )}
                  </button>
                  <button
                    onClick={() => navigateTo('ai-chat')}
                    className="p-1.5 rounded-full hover:bg-white/80 transition"
                    title="AI Help"
                  >
                    <HelpCircle className="w-4 h-4" />
                  </button>
                </div>
              </div>

              {/* Agent Notifications Slide-Over Tray */}
              {isNotificationsOpen && (
                <>
                  <div
                    onClick={() => setIsNotificationsOpen(false)}
                    className="fixed inset-0 z-30 bg-slate-900/15 backdrop-blur-[1px]"
                  />
                  <div className="fixed top-14 right-4 sm:right-6 z-40 w-[340px] sm:w-[390px] max-h-[82vh] bg-white/95 backdrop-blur-xl rounded-2xl shadow-2xl shadow-indigo-950/15 border border-indigo-100 flex flex-col overflow-hidden">
                    {/* Tray Header */}
                    <div className="px-4 py-3.5 bg-[#FAF9FE] border-b border-indigo-100/80 flex items-center justify-between">
                      <div className="flex items-center gap-2">
                        <div className="w-7 h-7 rounded-xl bg-indigo-50 border border-indigo-100 text-[#635BFF] flex items-center justify-center">
                          <Bell className="w-3.5 h-3.5" />
                        </div>
                        <div>
                          <div className="flex items-center gap-1.5">
                            <h3 className="text-xs font-bold text-slate-900">Agent Alerts</h3>
                            {unreadNotificationsCount > 0 && (
                              <span className="text-[10px] font-bold bg-indigo-50 text-[#635BFF] border border-indigo-200/80 px-1.5 py-0.2 rounded-full">
                                {unreadNotificationsCount} new
                              </span>
                            )}
                          </div>
                          <p className="text-[10px] text-slate-500">
                            Completed tasks, schedules & approvals
                          </p>
                        </div>
                      </div>

                      <div className="flex items-center gap-1.5">
                        {unreadNotificationsCount > 0 && (
                          <button
                            onClick={markAllNotificationsRead}
                            className="text-[11px] font-semibold text-[#635BFF] hover:underline px-1.5 py-1 cursor-pointer"
                          >
                            Mark all read
                          </button>
                        )}
                        <button
                          onClick={() => setIsNotificationsOpen(false)}
                          className="p-1 rounded-lg text-slate-400 hover:text-slate-600 hover:bg-indigo-50/60 cursor-pointer"
                        >
                          <X className="w-4 h-4" />
                        </button>
                      </div>
                    </div>

                    {/* Filter Pills */}
                    <div className="px-3.5 py-2 border-b border-indigo-50 bg-white flex items-center gap-1 overflow-x-auto no-scrollbar">
                      {[
                        { id: 'All', label: 'All' },
                        { id: 'completed', label: 'Completed' },
                        { id: 'scheduled', label: 'Scheduled' },
                        { id: 'approval', label: 'Approvals' },
                        { id: 'artifact', label: 'Artifacts' },
                      ].map((tab) => {
                        const active = notificationFilter === tab.id;
                        return (
                          <button
                            key={tab.id}
                            onClick={() => setNotificationFilter(tab.id)}
                            className={`px-2.5 py-1 rounded-xl text-[11px] font-semibold transition shrink-0 cursor-pointer ${
                              active
                                ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80'
                                : 'text-slate-500 hover:bg-slate-100/70'
                            }`}
                          >
                            {tab.label}
                          </button>
                        );
                      })}
                    </div>

                    {/* Notifications List */}
                    <div className="flex-1 overflow-y-auto p-2.5 space-y-2">
                      {agentNotifications
                        .filter(
                          (n) =>
                            notificationFilter === 'All' || n.type === notificationFilter
                        )
                        .map((notif) => {
                          const badgeColors =
                            notif.type === 'completed'
                              ? 'bg-emerald-50 text-emerald-700 border-emerald-200/80'
                              : notif.type === 'scheduled'
                              ? 'bg-indigo-50 text-[#635BFF] border-indigo-200/80'
                              : notif.type === 'approval'
                              ? 'bg-amber-50 text-amber-700 border-amber-200/80'
                              : 'bg-pink-50 text-pink-700 border-pink-200/80';

                          const IconComp =
                            notif.type === 'completed'
                              ? CheckCircle2
                              : notif.type === 'scheduled'
                              ? Clock
                              : notif.type === 'approval'
                              ? Zap
                              : Sparkles;

                          return (
                            <div
                              key={notif.id}
                              onClick={() => handleNotificationAction(notif)}
                              className={`p-3 rounded-2xl border transition cursor-pointer group ${
                                notif.unread
                                  ? 'bg-indigo-50/35 border-indigo-200/90 hover:bg-indigo-50/60'
                                  : 'bg-white border-indigo-100/70 hover:border-indigo-200'
                              }`}
                            >
                              <div className="flex items-start justify-between gap-2 mb-1">
                                <span
                                  className={`inline-flex items-center gap-1 text-[10px] font-bold px-2 py-0.5 rounded-full border ${badgeColors}`}
                                >
                                  <IconComp className="w-2.5 h-2.5" />
                                  <span>{notif.badge}</span>
                                </span>
                                <div className="flex items-center gap-1.5">
                                  <span className="text-[10px] text-slate-400">{notif.time}</span>
                                  {notif.unread && (
                                    <span className="w-2 h-2 rounded-full bg-[#635BFF]" />
                                  )}
                                </div>
                              </div>

                              <p className="text-xs font-bold text-slate-900 group-hover:text-[#635BFF] transition">
                                {notif.title}
                              </p>
                              <p className="text-[11px] text-slate-600 leading-relaxed mt-0.5">
                                {notif.detail}
                              </p>

                              {notif.requiresApproval ? (
                                <div className="flex items-center gap-2 mt-2.5 pt-2 border-t border-indigo-100/70">
                                  <button
                                    type="button"
                                    onClick={(e) => handleApproveNotification(e, notif.id)}
                                    className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-[11px] font-semibold px-3 py-1 rounded-xl shadow-2xs transition cursor-pointer"
                                  >
                                    Approve & Sync
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => handleNotificationAction(notif)}
                                    className="text-[11px] font-semibold text-slate-600 hover:text-[#635BFF] px-2 py-1 rounded-xl hover:bg-white transition cursor-pointer"
                                  >
                                    Review Sheet
                                  </button>
                                </div>
                              ) : (
                                <div className="flex items-center justify-end mt-1.5">
                                  <span className="text-[10px] font-semibold text-[#635BFF] opacity-80 group-hover:opacity-100 inline-flex items-center gap-0.5">
                                    <span>Open details</span>
                                    <ArrowRight className="w-2.5 h-2.5" />
                                  </span>
                                </div>
                              )}
                            </div>
                          );
                        })}
                    </div>
                  </div>
                </>
              )}

              {/* Center Hero Prompt Box */}
              <div className="max-w-2xl w-full mx-auto my-auto py-8 flex flex-col items-center text-center z-10">
                <WokSpaceLogo className="w-11 h-9 mb-3 drop-shadow-xs" />
                <h1 className="text-2xl sm:text-3xl font-bold text-slate-900 tracking-tight">
                  {dynamicGreeting.headline}
                </h1>
                <p className="text-xs sm:text-sm text-slate-500 mt-1 mb-6">
                  {dynamicGreeting.subline}
                </p>

                {/* Mode Tabs Pill Bar */}
                <div className="inline-flex flex-wrap items-center justify-center gap-1 bg-white/85 backdrop-blur-md p-1.5 rounded-2xl shadow-sm border border-white mb-3">
                  {[
                    { label: 'Ask Anything', icon: Sparkles },
                    { label: 'Create', icon: PenTool },
                    { label: 'Summarize', icon: FileText },
                    { label: 'Build', icon: Code2 },
                    { label: 'Analyse', icon: BarChart3 }
                  ].map((tab) => {
                    const TabIcon = tab.icon;
                    const active = activePromptTab === tab.label;
                    return (
                      <button
                        key={tab.label}
                        onClick={() => setActivePromptTab(tab.label)}
                        className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-medium transition-all ${
                          active
                            ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80 shadow-2xs font-semibold'
                            : 'text-slate-600 hover:bg-slate-100/70'
                        }`}
                      >
                        <TabIcon className="w-3.5 h-3.5" />
                        <span>{tab.label}</span>
                      </button>
                    );
                  })}
                </div>

                {/* Main Prompt Input Card */}
                <div className="w-full bg-white rounded-2xl shadow-lg shadow-indigo-500/5 border border-indigo-100/80 p-4 text-left">
                  <textarea
                    rows={2}
                    value={promptInput}
                    onChange={(e) => setPromptInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && !e.shiftKey) {
                        e.preventDefault();
                        handleHomeGenerate();
                      }
                    }}
                    placeholder={`Type your ${activePromptTab.toLowerCase()} request here...`}
                    className="w-full resize-none border-0 focus:outline-none text-sm text-slate-800 placeholder:text-slate-400 bg-transparent"
                  />

                  <div className="flex items-center justify-between pt-2 mt-1 border-t border-indigo-50">
                    <button
                      onClick={() => navigateTo('files')}
                      className="w-7 h-7 rounded-full bg-indigo-50/70 hover:bg-indigo-100 flex items-center justify-center text-[#635BFF] transition"
                      title="Attach Context File"
                    >
                      <Plus className="w-4 h-4" />
                    </button>

                    <div className="flex items-center gap-2">
                      <button
                        onClick={() =>
                          setPromptInput('Create a step-by-step plan to get a job in Dubai with ATS optimized resume.')
                        }
                        className="p-2 rounded-xl text-slate-400 hover:text-[#635BFF] hover:bg-indigo-50/60 transition"
                        title="Voice / Fill Sample"
                      >
                        <Mic className="w-4 h-4" />
                      </button>
                      <button
                        onClick={() => setActivePromptTab('Analyse')}
                        className="p-2 rounded-xl text-slate-400 hover:text-[#635BFF] hover:bg-indigo-50/60 transition"
                        title="Prompt Settings"
                      >
                        <SlidersHorizontal className="w-4 h-4" />
                      </button>
                      <button
                        onClick={() => handleHomeGenerate()}
                        className="flex items-center gap-1.5 bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-4 py-2 rounded-xl shadow-md shadow-indigo-500/25 transition cursor-pointer"
                      >
                        <span>Generate</span>
                        <ArrowRight className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>
                </div>

                {/* Model, Effort & Approval Selector Pills */}
                {renderModelEffortApprovalBar('home')}

                {/* Try These Examples */}
                <div className="w-full mt-4 text-left">
                  <p className="text-[11px] font-medium text-slate-500 mb-2 px-1">
                    Try these examples:
                  </p>
                  <div className="flex flex-wrap gap-2">
                    {[
                      { icon: '💼', text: 'Create a Dubai job search plan' },
                      { icon: '📄', text: 'Summarize this PDF' },
                      { icon: '🚀', text: 'Build a roadmap' }
                    ].map((ex) => (
                      <button
                        key={ex.text}
                        onClick={() => handleHomeGenerate(ex.text)}
                        className="flex items-center gap-1.5 bg-white/90 hover:bg-white text-slate-700 hover:text-[#635BFF] text-xs font-medium px-3 py-1.5 rounded-full border border-white shadow-2xs transition cursor-pointer"
                      >
                        <span>{ex.icon}</span>
                        <span>{ex.text}</span>
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              {/* Recent Artifacts Carousel */}
              <div className="max-w-3xl w-full mx-auto pt-4 z-10">
                <div className="flex items-center justify-between mb-2.5">
                  <h2 className="text-xs font-bold text-slate-800">Recent artifacts</h2>
                  <button
                    onClick={() => navigateTo('artifacts')}
                    className="flex items-center gap-1 text-[11px] font-semibold text-slate-600 hover:text-[#635BFF] transition"
                  >
                    <span>View all</span>
                    <ArrowRight className="w-3 h-3" />
                  </button>
                </div>

                <div className="grid grid-cols-2 sm:grid-cols-4 gap-3">
                  {[
                    { title: 'Dubai Hiring Trends', time: '1h ago', accent: 'from-[#635BFF] to-sky-500', target: 'ai-chat' },
                    { title: 'Marketing Plan', time: '2h ago', accent: 'from-amber-400 to-pink-500', target: 'projects' },
                    { title: 'Project Roadmap', time: '3h ago', accent: 'from-emerald-400 to-teal-500', target: 'tasks' },
                    { title: 'Data Dashboard', time: '1d ago', accent: 'from-[#7C69EF] to-[#635BFF]', target: 'sheets' },
                  ].map((art) => (
                    <div
                      key={art.title}
                      onClick={() => navigateTo(art.target)}
                      className="bg-white/90 hover:bg-white rounded-xl p-2 border border-white shadow-xs hover:shadow-md transition cursor-pointer group"
                    >
                      <div className={`h-16 rounded-lg bg-gradient-to-br ${art.accent} p-2 flex flex-col justify-between mb-2 overflow-hidden relative`}>
                        <div className="flex gap-1">
                          <span className="w-1.5 h-1.5 rounded-full bg-white/70" />
                          <span className="w-1.5 h-1.5 rounded-full bg-white/70" />
                        </div>
                        <div className="bg-white/95 rounded p-1.5 shadow-2xs">
                          <div className="h-1.5 w-3/4 bg-slate-300 rounded mb-1" />
                          <div className="h-1.5 w-1/2 bg-indigo-300 rounded" />
                        </div>
                      </div>
                      <div className="flex items-center justify-between gap-1 px-0.5">
                        <span className="text-[11px] font-semibold text-slate-800 truncate group-hover:text-[#635BFF]">
                          {art.title}
                        </span>
                        <span className="text-[9px] text-slate-400 shrink-0">{art.time}</span>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          )}

          {/* VIEW: ARTIFACTS STUDIO */}
          {activeView === 'artifacts' && (() => {
            const filteredArtifacts = artifactsList
              .filter((art) => artifactOwnerTab === 'All' || art.owner === artifactOwnerTab)
              .filter((art) => artifactCategoryFilter === 'All' || art.category === artifactCategoryFilter)
              .filter((art) => {
                const sq = artifactSearchQuery.trim().toLowerCase();
                if (!sq) return true;
                return (
                  art.title.toLowerCase().includes(sq) ||
                  art.category.toLowerCase().includes(sq) ||
                  art.summary.toLowerCase().includes(sq)
                );
              })
              .sort((a, b) => {
                if (artifactSortBy === 'az') return a.title.localeCompare(b.title);
                if (artifactSortBy === 'za') return b.title.localeCompare(a.title);
                return a.timestamp - b.timestamp;
              });

            const totalArtifactPages = Math.max(1, Math.ceil(filteredArtifacts.length / artifactsPerPage));
            const safeArtifactPage = Math.min(artifactPage, totalArtifactPages);
            const paginatedArtifacts = filteredArtifacts.slice(
              (safeArtifactPage - 1) * artifactsPerPage,
              safeArtifactPage * artifactsPerPage
            );

            const makeNewTiles = [
              { label: 'Docs', sub: '', bg: 'bg-indigo-100/90', iconColor: 'text-[#635BFF]', icon: FileText },
              { label: 'Slides', sub: '', bg: 'bg-amber-100/80', iconColor: 'text-amber-700', icon: Presentation },
              { label: 'Sheets', sub: '', badge: 'Beta', bg: 'bg-emerald-100/80', iconColor: 'text-emerald-700', icon: Table },
              { label: 'Design', sub: '', bg: 'bg-violet-100/90', iconColor: 'text-[#7C69EF]', icon: Palette },
              { label: 'Data', sub: '', bg: 'bg-rose-100/80', iconColor: 'text-rose-700', icon: BarChart3 },
              { label: 'Whiteboard', sub: '', badge: 'Beta', bg: 'bg-pink-100/80', iconColor: 'text-pink-700', icon: Shapes },
              { label: 'HubSpot Home', sub: 'HubSpot', bg: 'bg-orange-100/80', iconColor: 'text-orange-600', icon: Plug },
            ];

            return (
              <div
                className="flex-1 flex flex-col justify-between p-5 sm:p-7 overflow-y-auto"
                style={UNIFIED_CANVAS_BG}
              >
                <div className="max-w-5xl w-full mx-auto">
                  {/* Top Title + Pagination Controls */}
                  <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
                    <div className="flex items-center gap-2.5">
                      <button
                        onClick={handleBack}
                        className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                      >
                        <ArrowRight className="w-4 h-4 rotate-180" />
                      </button>
                      <h1 className="text-xl font-bold text-slate-900 tracking-tight">
                        Artifacts
                      </h1>
                    </div>

                    {/* Top Pagination Controls */}
                    <div className="flex items-center gap-2 bg-white/90 backdrop-blur-md border border-indigo-100/90 rounded-xl px-2.5 py-1 shadow-2xs text-xs">
                      <span className="text-[11px] font-medium text-slate-500">
                        Page <strong className="text-slate-800">{safeArtifactPage}</strong> of{' '}
                        <strong className="text-slate-800">{totalArtifactPages}</strong>
                      </span>
                      <div className="h-3.5 w-px bg-indigo-100" />
                      <button
                        onClick={() => setArtifactPage((p) => Math.max(1, p - 1))}
                        disabled={safeArtifactPage <= 1}
                        className="p-1 rounded-lg hover:bg-indigo-50 text-slate-600 disabled:opacity-35 cursor-pointer"
                        title="Previous Page"
                      >
                        <ChevronLeft className="w-3.5 h-3.5" />
                      </button>
                      {Array.from({ length: totalArtifactPages }, (_, idx) => idx + 1).map((pg) => (
                        <button
                          key={pg}
                          onClick={() => setArtifactPage(pg)}
                          className={`w-6 h-6 rounded-lg text-[11px] font-semibold transition cursor-pointer ${
                            safeArtifactPage === pg
                              ? 'bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white shadow-2xs'
                              : 'text-slate-600 hover:bg-indigo-50'
                          }`}
                        >
                          {pg}
                        </button>
                      ))}
                      <button
                        onClick={() => setArtifactPage((p) => Math.min(totalArtifactPages, p + 1))}
                        disabled={safeArtifactPage >= totalArtifactPages}
                        className="p-1 rounded-lg hover:bg-indigo-50 text-slate-600 disabled:opacity-35 cursor-pointer"
                        title="Next Page"
                      >
                        <ChevronRight className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>

                  {/* Filter Tabs + Search, Filter, Sort & Layout Controls */}
                  <div className="flex flex-wrap items-center justify-between gap-3 mb-5">
                    <div className="inline-flex items-center gap-1 bg-white/85 backdrop-blur-md p-1 rounded-2xl border border-white shadow-2xs">
                      {['All', 'Yours', 'Shared with you'].map((tab) => {
                        const active = artifactOwnerTab === tab;
                        return (
                          <button
                            key={tab}
                            onClick={() => {
                              setArtifactOwnerTab(tab);
                              setArtifactPage(1);
                            }}
                            className={`px-3 py-1 rounded-xl text-xs font-medium transition cursor-pointer ${
                              active
                                ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80 font-semibold shadow-2xs'
                                : 'text-slate-600 hover:bg-slate-100/70'
                            }`}
                          >
                            {tab}
                          </button>
                        );
                      })}
                    </div>

                    {/* Search Bar, Category Filter, Sort & View Toggle */}
                    <div className="flex flex-wrap items-center gap-2">
                      <div className="relative">
                        <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
                        <input
                          type="text"
                          value={artifactSearchQuery}
                          onChange={(e) => {
                            setArtifactSearchQuery(e.target.value);
                            setArtifactPage(1);
                          }}
                          placeholder="Search artifacts..."
                          className="bg-white/90 border border-indigo-100/90 rounded-xl pl-8 pr-3 py-1.5 text-xs text-slate-700 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-[#635BFF] w-44 sm:w-52 shadow-2xs"
                        />
                      </div>

                      <div className="flex items-center gap-1 bg-white/90 border border-indigo-100/90 rounded-xl px-2.5 py-1.5 text-xs text-slate-700 shadow-2xs">
                        <FilterIcon className="w-3 h-3 text-[#635BFF]" />
                        <select
                          value={artifactCategoryFilter}
                          onChange={(e) => {
                            setArtifactCategoryFilter(e.target.value);
                            setArtifactPage(1);
                          }}
                          className="bg-transparent text-xs font-medium text-slate-700 focus:outline-none cursor-pointer"
                        >
                          <option value="All">All Types</option>
                          <option value="Docs">Docs</option>
                          <option value="Design">Design</option>
                          <option value="Design System">Design System</option>
                          <option value="Sheets">Sheets</option>
                          <option value="Slides">Slides</option>
                          <option value="Data">Data</option>
                          <option value="Whiteboard">Whiteboard</option>
                        </select>
                      </div>

                      <div className="flex items-center gap-1 bg-white/90 border border-indigo-100/90 rounded-xl px-2.5 py-1.5 text-xs text-slate-700 shadow-2xs">
                        <ArrowUpDown className="w-3 h-3 text-[#635BFF]" />
                        <select
                          value={artifactSortBy}
                          onChange={(e) => setArtifactSortBy(e.target.value)}
                          className="bg-transparent text-xs font-medium text-slate-700 focus:outline-none cursor-pointer"
                        >
                          <option value="recent">Recent</option>
                          <option value="az">Name (A–Z)</option>
                          <option value="za">Name (Z–A)</option>
                        </select>
                      </div>

                      <button
                        onClick={() =>
                          setArtifactViewLayout(artifactViewLayout === 'grid' ? 'list' : 'grid')
                        }
                        className="p-1.5 bg-white/90 border border-indigo-100/90 rounded-xl text-slate-600 hover:text-[#635BFF] hover:bg-indigo-50/50 cursor-pointer shadow-2xs"
                        title="Toggle Grid / List View"
                      >
                        {artifactViewLayout === 'grid' ? (
                          <List className="w-3.5 h-3.5" />
                        ) : (
                          <LayoutGrid className="w-3.5 h-3.5" />
                        )}
                      </button>

                      <button
                        onClick={() =>
                          handleCreateArtifact(null, 'Docs', `New Artifact ${artifactsList.length + 1}`)
                        }
                        className="p-1.5 bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white rounded-xl hover:opacity-95 cursor-pointer shadow-xs"
                        title="Create Blank Artifact"
                      >
                        <Plus className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>

                  {/* "Make something new" Quick-Create Row */}
                  <div className="mb-6">
                    <p className="text-xs font-semibold text-slate-600 mb-2.5">Make something new</p>
                    <div className="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-8 gap-2.5">
                      {makeNewTiles.map((tile) => {
                        const TIcon = tile.icon;
                        return (
                          <button
                            key={tile.label}
                            onClick={() =>
                              handleCreateArtifact(null, tile.label, `Untitled ${tile.label}`)
                            }
                            className="group text-left flex flex-col cursor-pointer"
                          >
                            <div
                              className={`h-16 w-full rounded-2xl ${tile.bg} border border-white relative flex items-center justify-center shadow-2xs group-hover:scale-[1.03] group-hover:shadow-sm transition`}
                            >
                              {tile.badge && (
                                <span className="absolute top-1.5 left-1.5 bg-white/90 text-[#635BFF] text-[9px] font-bold px-1.5 py-0.2 rounded-full">
                                  {tile.badge}
                                </span>
                              )}
                              {tile.label === 'HubSpot Home' ? (
                                <div className="w-8 h-8 rounded-xl bg-white flex items-center justify-center shadow-2xs">
                                  <TIcon className={`w-4 h-4 ${tile.iconColor}`} />
                                </div>
                              ) : (
                                <TIcon className={`w-6 h-6 ${tile.iconColor}`} />
                              )}
                            </div>
                            <span className="text-xs font-semibold text-slate-800 mt-1.5 truncate group-hover:text-[#635BFF]">
                              {tile.label}
                            </span>
                            {tile.sub && (
                              <span className="text-[10px] text-slate-400 leading-none">
                                {tile.sub}
                              </span>
                            )}
                          </button>
                        );
                      })}

                      <button
                        onClick={() =>
                          handleCreateArtifact(null, 'Docs', `Custom Workspace ${artifactsList.length + 1}`)
                        }
                        className="h-16 rounded-2xl bg-white/80 hover:bg-white border border-indigo-100/90 flex items-center justify-center text-[#635BFF] transition cursor-pointer shadow-2xs"
                        title="More Templates"
                      >
                        <Plus className="w-4 h-4" />
                      </button>
                    </div>
                  </div>

                  {/* Selected Artifact Preview Drawer */}
                  {selectedArtifact && (
                    <div className="mb-5 bg-white/95 rounded-2xl p-4 border border-indigo-200 shadow-sm">
                      <div className="flex items-center justify-between mb-1.5">
                        <div className="flex items-center gap-2">
                          <span className="text-[11px] font-bold text-[#635BFF] uppercase tracking-wider">
                            {selectedArtifact.category}
                          </span>
                          <span className="text-slate-300">•</span>
                          <span className="text-xs text-slate-400">{selectedArtifact.updated}</span>
                        </div>
                        <button
                          onClick={() => setSelectedArtifact(null)}
                          className="text-slate-400 hover:text-slate-600"
                        >
                          <X className="w-4 h-4" />
                        </button>
                      </div>
                      <h3 className="text-base font-bold text-slate-900 mb-1">
                        {selectedArtifact.title}
                      </h3>
                      <p className="text-xs text-slate-600 leading-relaxed">
                        {selectedArtifact.summary}
                      </p>
                    </div>
                  )}

                  {/* Artifacts Showcase Cards Grid */}
                  {paginatedArtifacts.length === 0 ? (
                    <div className="bg-white/90 rounded-2xl border border-dashed border-indigo-200 py-12 text-center text-xs text-slate-400">
                      No artifacts match your current filter or search.
                    </div>
                  ) : (
                    <div
                      className={
                        artifactViewLayout === 'grid'
                          ? 'grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4'
                          : 'flex flex-col gap-3'
                      }
                    >
                      {paginatedArtifacts.map((art) => (
                        <div
                          key={art.id}
                          onClick={() => setSelectedArtifact(art)}
                          className="bg-white/95 rounded-2xl border border-indigo-100/80 hover:border-indigo-300 shadow-2xs hover:shadow-md transition cursor-pointer overflow-hidden flex flex-col group"
                        >
                          {artifactViewLayout === 'grid' && (
                            <div className="h-36 p-3 pb-0 relative overflow-hidden bg-gradient-to-b from-indigo-50/70 to-white">
                              {art.previewStyle === 'doc-blank' && (
                                <div className="h-full bg-indigo-100/70 rounded-t-xl p-3 pt-4">
                                  <div className="bg-white h-full rounded-t-lg p-3 shadow-2xs border border-indigo-100/60">
                                    <p className="font-semibold text-xs text-slate-800">Untitled</p>
                                  </div>
                                </div>
                              )}

                              {art.previewStyle === 'wokspace-brand' && (
                                <div className="h-full bg-pink-100/60 rounded-t-xl p-3 pt-4">
                                  <div className="bg-white h-full rounded-t-lg p-3 shadow-2xs border border-indigo-100/60 flex items-center justify-between gap-2">
                                    <span className="font-bold text-xs text-slate-900">Musaid AI</span>
                                    <div className="flex gap-1 h-12 flex-1">
                                      <div className="flex-1 bg-gradient-to-br from-[#FF8A00] to-[#FF2E93] rounded-sm" />
                                      <div className="w-4 bg-[#635BFF] rounded-sm" />
                                    </div>
                                  </div>
                                </div>
                              )}

                              {art.previewStyle === 'onespace-doc' && (
                                <div className="h-full bg-indigo-100/70 rounded-t-xl p-3 pt-4">
                                  <div className="bg-white h-full rounded-t-lg p-3 shadow-2xs border border-indigo-100/60 text-left">
                                    <p className="text-xs font-bold text-slate-900 leading-tight">
                                      OneSpace — Macro Reverse-Engineering Blueprint
                                    </p>
                                    <p className="text-[9px] text-slate-400 mt-0.5">Nov 29, 2026</p>
                                    <p className="text-[10px] font-bold text-[#635BFF] mt-1.5">Verdict</p>
                                    <p className="text-[8px] text-slate-500 line-clamp-2">
                                      Recreate Macro’s product model and patterns as OneSpace.
                                    </p>
                                  </div>
                                </div>
                              )}

                              {art.previewStyle === 'clickup-ui' && (
                                <div className="h-full bg-violet-100/70 rounded-t-xl p-3 pt-4">
                                  <div className="bg-white h-full rounded-t-lg p-2.5 shadow-2xs border border-indigo-100/60 grid grid-cols-2 gap-1.5">
                                    <div className="bg-indigo-50 rounded p-1.5 space-y-1">
                                      <div className="h-1.5 w-2/3 bg-[#635BFF]/60 rounded" />
                                      <div className="h-1.5 w-1/2 bg-slate-200 rounded" />
                                    </div>
                                    <div className="bg-amber-50 rounded p-1.5 space-y-1">
                                      <div className="h-1.5 w-3/4 bg-amber-300 rounded" />
                                      <div className="h-1.5 w-1/2 bg-slate-200 rounded" />
                                    </div>
                                  </div>
                                </div>
                              )}

                              {art.previewStyle === 'sheet-grid' && (
                                <div className="h-full bg-emerald-100/70 rounded-t-xl p-3 pt-4">
                                  <div className="bg-white h-full rounded-t-lg p-2.5 shadow-2xs border border-indigo-100/60">
                                    <p className="text-[10px] font-bold text-slate-800 mb-1.5">Untitled</p>
                                    <div className="grid grid-cols-4 gap-1">
                                      {Array.from({ length: 12 }).map((_, i) => (
                                        <div key={i} className="h-2 bg-indigo-50 rounded-2xs" />
                                      ))}
                                    </div>
                                  </div>
                                </div>
                              )}

                              {art.previewStyle === 'site-review' && (
                                <div className="h-full bg-purple-100/70 rounded-t-xl p-3 pt-4">
                                  <div className="bg-white h-full rounded-t-lg p-3 shadow-2xs border border-indigo-100/60 flex flex-col justify-center text-center">
                                    <p className="text-[10px] font-bold text-slate-900">
                                      A chatbot answers. Musaid delivers.
                                    </p>
                                    <div className="mt-1.5 flex justify-center gap-1">
                                      <span className="h-2 w-10 bg-[#635BFF] rounded-full" />
                                      <span className="h-2 w-8 bg-indigo-100 rounded-full" />
                                    </div>
                                  </div>
                                </div>
                              )}
                            </div>
                          )}

                          {/* Card Footer Metadata */}
                          <div className="p-3.5 flex items-center justify-between gap-2 bg-white">
                            <div className="min-w-0">
                              <h3 className="text-xs font-bold text-slate-900 truncate group-hover:text-[#635BFF] transition">
                                {art.title}
                              </h3>
                              <p className="text-[11px] text-slate-500 mt-0.5">
                                {art.category} · {art.updated}
                              </p>
                            </div>
                            <span className="text-[10px] font-semibold text-[#635BFF] bg-indigo-50 px-2 py-0.5 rounded-full shrink-0">
                              {art.owner}
                            </span>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* Bottom Artifact Creation Prompt Box */}
                <div className="max-w-3xl w-full mx-auto pt-6">
                  <form
                    onSubmit={(e) => handleCreateArtifact(e)}
                    className="bg-white rounded-2xl border border-indigo-100/90 shadow-md shadow-indigo-500/5 px-4 py-2.5 flex items-center gap-2"
                  >
                    <Sparkles className="w-4 h-4 text-[#635BFF] shrink-0" />
                    <input
                      type="text"
                      value={artifactPrompt}
                      onChange={(e) => setArtifactPrompt(e.target.value)}
                      placeholder="Describe a new artifact to generate (Doc, Sheet, Slide, or App)..."
                      className="flex-1 text-xs sm:text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none bg-transparent"
                    />
                    <button
                      type="submit"
                      className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-4 py-1.5 rounded-xl shadow-xs transition cursor-pointer shrink-0"
                    >
                      Create
                    </button>
                  </form>
                  {renderModelEffortApprovalBar('artifacts')}
                </div>
              </div>
            );
          })()}

          {/* VIEW: SCHEDULED JOBS & TEMPLATES */}
          {activeView === 'scheduled' && (
            <div
              className="flex-1 flex flex-col justify-between p-5 sm:p-6 overflow-y-auto"
              style={UNIFIED_CANVAS_BG}
            >
              <div className="max-w-4xl w-full mx-auto space-y-5">
                <div className="flex items-center justify-between">
                  <div className="flex items-center gap-2.5">
                    <button
                      onClick={handleBack}
                      className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                    >
                      <ArrowRight className="w-4 h-4 rotate-180" />
                    </button>
                    <div>
                      <h1 className="text-lg font-bold text-slate-900">Scheduled Automations</h1>
                      <p className="text-xs text-slate-500">
                        Recurring workflows powered by Musaid AI coworker agents
                      </p>
                    </div>
                  </div>
                </div>

                {/* Active Scheduled Jobs List */}
                <div className="space-y-2.5">
                  {scheduledJobs.map((job) => (
                    <div
                      key={job.id}
                      className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs flex flex-wrap items-center justify-between gap-3"
                    >
                      <div className="flex items-start gap-3">
                        <div className="w-9 h-9 rounded-xl bg-indigo-50 text-[#635BFF] border border-indigo-100 flex items-center justify-center shrink-0">
                          <Clock className="w-4 h-4" />
                        </div>
                        <div>
                          <h3 className="text-xs font-bold text-slate-900">{job.title}</h3>
                          <p className="text-[11px] text-slate-500 mt-0.5">
                            {job.schedule} · {job.source} · Last run: {job.lastRun}
                          </p>
                        </div>
                      </div>

                      <div className="flex items-center gap-2">
                        <span
                          className={`text-[10px] font-bold px-2.5 py-0.5 rounded-full ${
                            job.status === 'Active'
                              ? 'bg-emerald-50 text-emerald-700 border border-emerald-200/80'
                              : 'bg-slate-100 text-slate-500'
                          }`}
                        >
                          {job.status}
                        </span>
                        <button
                          onClick={() => toggleScheduleStatus(job.id)}
                          className="p-1.5 rounded-xl border border-indigo-100 hover:bg-indigo-50 text-slate-600 hover:text-[#635BFF] cursor-pointer transition"
                          title={job.status === 'Active' ? 'Pause Schedule' : 'Resume Schedule'}
                        >
                          {job.status === 'Active' ? (
                            <Pause className="w-3.5 h-3.5" />
                          ) : (
                            <Play className="w-3.5 h-3.5" />
                          )}
                        </button>
                      </div>
                    </div>
                  ))}
                </div>

                {/* Sample Schedule Templates */}
                <div>
                  <p className="text-xs font-bold text-slate-700 mb-2.5">Quick Schedule Templates</p>
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                    {[
                      { title: 'Daily Dubai Job Alerts', cadence: 'Daily · 8:00 AM' },
                      { title: 'Weekly KPI & Sheets Digest', cadence: 'Every Fri · 5:00 PM' },
                      { title: 'Morning Inbox & Calendar Brief', cadence: 'Weekdays · 7:30 AM' },
                    ].map((tpl) => (
                      <button
                        key={tpl.title}
                        onClick={() => handleCreateSchedule(tpl.title, tpl.cadence)}
                        className="bg-white/90 hover:bg-white hover:border-indigo-300 border border-indigo-100/80 rounded-2xl p-3.5 text-left transition shadow-2xs cursor-pointer"
                      >
                        <p className="text-xs font-bold text-slate-800">{tpl.title}</p>
                        <p className="text-[10px] text-[#635BFF] font-semibold mt-1">+ {tpl.cadence}</p>
                      </button>
                    ))}
                  </div>
                </div>
              </div>

              {/* Bottom Schedule Prompt Composer */}
              <div className="max-w-3xl w-full mx-auto pt-6">
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    handleCreateSchedule();
                  }}
                  className="bg-white rounded-2xl border border-indigo-100/90 shadow-md shadow-indigo-500/5 px-4 py-2.5 flex items-center gap-2"
                >
                  <Clock className="w-4 h-4 text-[#635BFF] shrink-0" />
                  <input
                    type="text"
                    value={schedulePrompt}
                    onChange={(e) => setSchedulePrompt(e.target.value)}
                    placeholder="Schedule a new recurring task (e.g., Check Careem careers every morning)..."
                    className="flex-1 text-xs sm:text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none bg-transparent"
                  />
                  <button
                    type="submit"
                    className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-4 py-1.5 rounded-xl shadow-xs transition cursor-pointer shrink-0"
                  >
                    Schedule
                  </button>
                </form>
                {renderModelEffortApprovalBar('scheduled')}
              </div>
            </div>
          )}

          {/* VIEW: PLUGIN MARKETPLACE */}
          {activeView === 'plugins' && (() => {
            const filteredPlugins = marketplaceItems
              .filter((item) => marketplaceTab === 'All' || item.category === marketplaceTab)
              .filter((item) => {
                if (pluginStatusFilter === 'Installed') return item.installed;
                if (pluginStatusFilter === 'Available') return !item.installed;
                return true;
              })
              .filter((item) => {
                const sq = pluginSearchQuery.trim().toLowerCase();
                if (!sq) return true;
                return (
                  item.name.toLowerCase().includes(sq) ||
                  item.desc.toLowerCase().includes(sq) ||
                  item.author.toLowerCase().includes(sq) ||
                  item.category.toLowerCase().includes(sq)
                );
              })
              .sort((a, b) => {
                if (pluginSortBy === 'az') return a.name.localeCompare(b.name);
                if (pluginSortBy === 'za') return b.name.localeCompare(a.name);
                return a.popularity - b.popularity;
              });

            const totalPluginPages = Math.max(1, Math.ceil(filteredPlugins.length / pluginsPerPage));
            const safePluginPage = Math.min(pluginPage, totalPluginPages);
            const paginatedPlugins = filteredPlugins.slice(
              (safePluginPage - 1) * pluginsPerPage,
              safePluginPage * pluginsPerPage
            );

            return (
              <div className="flex-1 p-5 sm:p-7 overflow-y-auto" style={UNIFIED_CANVAS_BG}>
                <div className="max-w-5xl w-full mx-auto">
                  {/* Top Title + Top Pagination Bar */}
                  <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
                    <div className="flex items-center gap-2.5">
                      <button
                        onClick={handleBack}
                        className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                      >
                        <ArrowRight className="w-4 h-4 rotate-180" />
                      </button>
                      <h1 className="text-xl font-bold text-slate-900 tracking-tight">
                        All plugins
                      </h1>
                    </div>

                    {/* Top Pagination Controls */}
                    <div className="flex items-center gap-2 bg-white/90 backdrop-blur-md border border-indigo-100/90 rounded-xl px-2.5 py-1 shadow-2xs text-xs">
                      <span className="text-[11px] font-medium text-slate-500">
                        Page <strong className="text-slate-800">{safePluginPage}</strong> of{' '}
                        <strong className="text-slate-800">{totalPluginPages}</strong>
                      </span>
                      <div className="h-3.5 w-px bg-indigo-100" />
                      <button
                        onClick={() => setPluginPage((p) => Math.max(1, p - 1))}
                        disabled={safePluginPage <= 1}
                        className="p-1 rounded-lg hover:bg-indigo-50 text-slate-600 disabled:opacity-35 cursor-pointer"
                        title="Previous Page"
                      >
                        <ChevronLeft className="w-3.5 h-3.5" />
                      </button>
                      {Array.from({ length: totalPluginPages }, (_, idx) => idx + 1).map((pg) => (
                        <button
                          key={pg}
                          onClick={() => setPluginPage(pg)}
                          className={`w-6 h-6 rounded-lg text-[11px] font-semibold transition cursor-pointer ${
                            safePluginPage === pg
                              ? 'bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white shadow-2xs'
                              : 'text-slate-600 hover:bg-indigo-50'
                          }`}
                        >
                          {pg}
                        </button>
                      ))}
                      <button
                        onClick={() => setPluginPage((p) => Math.min(totalPluginPages, p + 1))}
                        disabled={safePluginPage >= totalPluginPages}
                        className="p-1 rounded-lg hover:bg-indigo-50 text-slate-600 disabled:opacity-35 cursor-pointer"
                        title="Next Page"
                      >
                        <ChevronRight className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  </div>

                  {/* Search Bar + Segmented Tabs + Filter/Sort + Add Dropdown */}
                  <div className="flex flex-wrap items-center gap-2.5 mb-5">
                    <div className="relative flex-1 min-w-[200px]">
                      <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2" />
                      <input
                        type="text"
                        value={pluginSearchQuery}
                        onChange={(e) => {
                          setPluginSearchQuery(e.target.value);
                          setPluginPage(1);
                        }}
                        placeholder="Search connectors & skills..."
                        className="w-full bg-white/90 focus:bg-white border border-indigo-100/90 focus:border-[#635BFF] rounded-xl pl-9 pr-3 py-1.5 text-xs text-slate-800 placeholder:text-slate-400 focus:outline-none transition shadow-2xs"
                      />
                    </div>

                    <div className="inline-flex items-center bg-white/85 backdrop-blur-md p-1 rounded-2xl border border-white shadow-2xs">
                      {['All', 'Connectors', 'Skills'].map((cat) => {
                        const active = marketplaceTab === cat;
                        return (
                          <button
                            key={cat}
                            onClick={() => {
                              setMarketplaceTab(cat);
                              setPluginPage(1);
                            }}
                            className={`px-3 py-1 rounded-xl text-xs font-medium transition cursor-pointer ${
                              active
                                ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80 font-semibold shadow-2xs'
                                : 'text-slate-600 hover:text-[#635BFF]'
                            }`}
                          >
                            {cat}
                          </button>
                        );
                      })}
                    </div>

                    <div className="flex items-center gap-1 bg-white/90 border border-indigo-100/90 rounded-xl px-2.5 py-1.5 text-xs text-slate-700 shadow-2xs">
                      <FilterIcon className="w-3 h-3 text-[#635BFF]" />
                      <select
                        value={pluginStatusFilter}
                        onChange={(e) => {
                          setPluginStatusFilter(e.target.value);
                          setPluginPage(1);
                        }}
                        className="bg-transparent text-xs font-medium text-slate-700 focus:outline-none cursor-pointer"
                      >
                        <option value="All">All Status</option>
                        <option value="Installed">Connected</option>
                        <option value="Available">Not Connected</option>
                      </select>
                    </div>

                    <div className="flex items-center gap-1 bg-white/90 border border-indigo-100/90 rounded-xl px-2.5 py-1.5 text-xs text-slate-700 shadow-2xs">
                      <ArrowUpDown className="w-3 h-3 text-[#635BFF]" />
                      <select
                        value={pluginSortBy}
                        onChange={(e) => setPluginSortBy(e.target.value)}
                        className="bg-transparent text-xs font-medium text-slate-700 focus:outline-none cursor-pointer"
                      >
                        <option value="popular">Most used first</option>
                        <option value="az">Name (A–Z)</option>
                        <option value="za">Name (Z–A)</option>
                      </select>
                    </div>

                    <div className="relative">
                      <button
                        type="button"
                        onClick={() => setIsAddPluginMenuOpen(!isAddPluginMenuOpen)}
                        className="flex items-center gap-1.5 bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-3.5 py-1.5 rounded-xl shadow-xs shadow-indigo-500/20 transition cursor-pointer"
                      >
                        <span>Add</span>
                        <ChevronDown className="w-3.5 h-3.5 text-white/80" />
                      </button>

                      {isAddPluginMenuOpen && (
                        <div className="absolute right-0 mt-1.5 w-48 bg-white rounded-xl shadow-lg border border-indigo-100 py-1.5 z-30">
                          <button
                            type="button"
                            onClick={() => {
                              setCustomPluginCategory('Connectors');
                              setIsAddPluginModalOpen(true);
                              setIsAddPluginMenuOpen(false);
                            }}
                            className="w-full px-3 py-1.5 text-left text-xs font-medium text-slate-700 hover:bg-indigo-50/70 hover:text-[#635BFF] flex items-center gap-2"
                          >
                            <Plug className="w-3.5 h-3.5 text-[#635BFF]" />
                            <span>Add Custom Connector</span>
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              setCustomPluginCategory('Skills');
                              setIsAddPluginModalOpen(true);
                              setIsAddPluginMenuOpen(false);
                            }}
                            className="w-full px-3 py-1.5 text-left text-xs font-medium text-slate-700 hover:bg-indigo-50/70 hover:text-[#635BFF] flex items-center gap-2"
                          >
                            <Cpu className="w-3.5 h-3.5 text-amber-500" />
                            <span>Create New Skill</span>
                          </button>
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Inline Add Custom Plugin / Connector Form */}
                  {isAddPluginModalOpen && (
                    <form
                      onSubmit={handleCreateCustomPlugin}
                      className="mb-5 bg-white/95 rounded-2xl p-4 border border-indigo-200 shadow-sm flex flex-wrap items-center gap-2.5"
                    >
                      <select
                        value={customPluginCategory}
                        onChange={(e) => setCustomPluginCategory(e.target.value)}
                        className="bg-indigo-50 text-xs font-semibold text-[#635BFF] px-3 py-2 rounded-xl focus:outline-none"
                      >
                        <option value="Connectors">Connector</option>
                        <option value="Skills">Skill</option>
                      </select>
                      <input
                        type="text"
                        required
                        value={customPluginName}
                        onChange={(e) => setCustomPluginName(e.target.value)}
                        placeholder="Plugin or MCP server name (e.g., Zoho CRM, Slack)..."
                        className="flex-1 min-w-[180px] text-xs border border-indigo-100 rounded-xl px-3 py-2 focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                        autoFocus
                      />
                      <input
                        type="text"
                        value={customPluginDesc}
                        onChange={(e) => setCustomPluginDesc(e.target.value)}
                        placeholder="Short description..."
                        className="flex-1 min-w-[180px] text-xs border border-indigo-100 rounded-xl px-3 py-2 focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                      />
                      <button
                        type="submit"
                        className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white text-xs font-semibold px-4 py-2 rounded-xl transition cursor-pointer"
                      >
                        Add Plugin
                      </button>
                      <button
                        type="button"
                        onClick={() => setIsAddPluginModalOpen(false)}
                        className="text-xs text-slate-500 hover:text-slate-700 px-2 py-2"
                      >
                        Cancel
                      </button>
                    </form>
                  )}

                  <p className="text-xs font-semibold text-slate-500 mb-3">
                    {pluginSortBy === 'popular'
                      ? 'Most used first'
                      : pluginSortBy === 'az'
                      ? 'Sorted A to Z'
                      : 'Sorted Z to A'}
                  </p>

                  {paginatedPlugins.length === 0 ? (
                    <div className="bg-white/90 rounded-2xl border border-dashed border-indigo-200 py-12 text-center text-xs text-slate-400">
                      No plugins match your current search or filter.
                    </div>
                  ) : (
                    <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                      {paginatedPlugins.map((item) => (
                        <div
                          key={item.id}
                          className="group flex items-start justify-between gap-3 p-3.5 rounded-2xl bg-white/90 hover:bg-white border border-indigo-100/80 hover:border-indigo-300 shadow-2xs hover:shadow-sm transition"
                        >
                          <div className="flex items-start gap-3.5 min-w-0">
                            <div
                              className={`w-9 h-9 rounded-xl ${item.iconBg} flex items-center justify-center font-bold text-xs shrink-0 mt-0.5 shadow-2xs`}
                            >
                              {item.iconText}
                            </div>

                            <div className="min-w-0">
                              <div className="flex items-center gap-1.5">
                                <h3 className="text-[13px] font-semibold text-slate-900 truncate group-hover:text-[#635BFF] transition">
                                  {item.name}
                                </h3>
                                <BadgeCheck className="w-3.5 h-3.5 text-[#635BFF]/70 shrink-0" />
                              </div>
                              <p className="text-xs text-slate-600 truncate mt-0.5">
                                {item.desc}
                              </p>
                              <p className="text-[11px] text-slate-400 mt-1">
                                {item.category === 'Connectors' ? 'Connector' : 'Skill'} · {item.author}
                              </p>
                            </div>
                          </div>

                          <button
                            type="button"
                            onClick={() => togglePluginInstall(item.id)}
                            title={item.installed ? 'Connected (Click to remove)' : `Add ${item.name}`}
                            className={`w-7 h-7 rounded-xl flex items-center justify-center shrink-0 transition cursor-pointer ${
                              item.installed
                                ? 'bg-emerald-50 text-emerald-600 border border-emerald-200'
                                : 'bg-indigo-50/70 group-hover:bg-[#635BFF] text-[#635BFF] group-hover:text-white border border-indigo-100 shadow-2xs'
                            }`}
                          >
                            {item.installed ? (
                              <Check className="w-3.5 h-3.5" />
                            ) : (
                              <Plus className="w-3.5 h-3.5" />
                            )}
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            );
          })()}

          {/* VIEW: CLICKUP-STYLE PERSONAL SPACE & FOLDER WORKSPACE */}
          {activeView === 'space-detail' && currentSpace && (
            <div className="flex-1 p-5 sm:p-6 flex flex-col" style={UNIFIED_CANVAS_BG}>
              <div className="flex flex-wrap items-center justify-between gap-3 mb-5">
                <div className="flex items-center gap-3">
                  <button
                    onClick={handleBack}
                    className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                  >
                    <ArrowRight className="w-4 h-4 rotate-180" />
                  </button>
                  <div
                    className={`w-10 h-10 rounded-xl bg-gradient-to-tr ${currentSpace.color} text-white font-bold text-base flex items-center justify-center shadow-sm`}
                  >
                    {currentSpace.initial}
                  </div>
                  <div>
                    <div className="flex items-center gap-2">
                      <h1 className="text-lg font-bold text-slate-900">{currentSpace.name}</h1>
                      <span className="text-[10px] font-semibold bg-indigo-50 text-[#635BFF] border border-indigo-100 px-2 py-0.5 rounded-full">
                        Personal Space
                      </span>
                    </div>
                    <p className="text-xs text-slate-500">
                      Organize Folders with Tasks, Documents, Sheets, Whiteboards, Dashboards & Live Artifacts
                    </p>
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    onClick={() => setIsAddingFolder(!isAddingFolder)}
                    className="flex items-center gap-1.5 bg-white/90 hover:bg-white border border-indigo-100 text-slate-700 text-xs font-semibold px-3.5 py-2 rounded-xl shadow-2xs transition cursor-pointer"
                  >
                    <FolderPlus className="w-3.5 h-3.5 text-amber-500" />
                    <span>New Folder</span>
                  </button>
                </div>
              </div>

              {isAddingFolder && (
                <form
                  onSubmit={handleCreateFolderInSpace}
                  className="mb-4 bg-white/95 p-3 rounded-2xl border border-indigo-200 flex items-center gap-2 shadow-xs"
                >
                  <Folder className="w-4 h-4 text-amber-500 ml-1" />
                  <input
                    type="text"
                    value={newFolderName}
                    onChange={(e) => setNewFolderName(e.target.value)}
                    placeholder="Folder name (e.g., Q1 Roadmap, Client Deliverables)..."
                    className="flex-1 text-xs focus:outline-none"
                    autoFocus
                  />
                  <button
                    type="submit"
                    className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white text-xs font-semibold px-3.5 py-1.5 rounded-xl"
                  >
                    Create Folder
                  </button>
                </form>
              )}

              {/* Folder Tabs inside Space */}
              <div className="inline-flex items-center gap-1.5 overflow-x-auto bg-white/85 backdrop-blur-md p-1.5 rounded-2xl border border-white shadow-2xs mb-5 self-start">
                {currentSpace.folders.map((fld) => {
                  const active = currentFolder?.id === fld.id;
                  return (
                    <button
                      key={fld.id}
                      onClick={() => setActiveFolderId(fld.id)}
                      className={`flex items-center gap-2 px-3.5 py-1.5 rounded-xl text-xs font-semibold transition shrink-0 cursor-pointer ${
                        active
                          ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80 shadow-2xs'
                          : 'text-slate-600 hover:bg-slate-100/70'
                      }`}
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                      <span>{fld.name}</span>
                      <span
                        className={`text-[10px] px-1.5 py-0.2 rounded-full ${
                          active ? 'bg-[#635BFF] text-white' : 'bg-slate-100 text-slate-500'
                        }`}
                      >
                        {fld.items.length}
                      </span>
                    </button>
                  );
                })}
              </div>

              {currentFolder && (
                <>
                  <form
                    onSubmit={handleCreateSpaceItem}
                    className="bg-white/95 rounded-2xl p-3 border border-indigo-100/90 shadow-xs mb-5 flex flex-wrap items-center gap-2"
                  >
                    <select
                      value={newItemType}
                      onChange={(e) => setNewItemType(e.target.value)}
                      className="bg-indigo-50 text-[#635BFF] text-xs font-semibold px-3 py-2 rounded-xl focus:outline-none cursor-pointer"
                    >
                      <option value="Task">+ Task</option>
                      <option value="Document">+ Document</option>
                      <option value="Sheets">+ Sheets</option>
                      <option value="Whiteboard">+ Whiteboard</option>
                      <option value="Dashboard">+ Dashboard</option>
                      <option value="Live Artifact">+ Live Artifact</option>
                    </select>

                    <input
                      type="text"
                      value={newItemTitle}
                      onChange={(e) => setNewItemTitle(e.target.value)}
                      placeholder={`Create a new ${newItemType} inside "${currentFolder.name}"...`}
                      className="flex-1 min-w-[200px] text-xs text-slate-800 placeholder:text-slate-400 px-2 py-1.5 focus:outline-none"
                    />

                    <button
                      type="submit"
                      className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-4 py-2 rounded-xl shadow-xs transition cursor-pointer"
                    >
                      Create {newItemType}
                    </button>
                  </form>

                  {currentFolder.items.length === 0 ? (
                    <div className="flex-1 flex flex-col items-center justify-center text-center py-12 bg-white/90 rounded-2xl border border-dashed border-indigo-200">
                      <FolderOpen className="w-8 h-8 text-indigo-300 mb-2" />
                      <p className="text-xs font-semibold text-slate-700">
                        "{currentFolder.name}" is empty
                      </p>
                      <p className="text-[11px] text-slate-400 mt-0.5">
                        Use the bar above to add a Task, Document, Sheet, Whiteboard, Dashboard, or Live Artifact.
                      </p>
                    </div>
                  ) : (
                    <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3.5">
                      {currentFolder.items.map((item) => {
                        const typeMeta = {
                          Task: { icon: CheckCircle2, color: 'bg-emerald-50 text-emerald-700 border border-emerald-200/70', target: 'tasks' },
                          Document: { icon: FileText, color: 'bg-indigo-50 text-[#635BFF] border border-indigo-200/70', target: 'artifacts' },
                          Sheets: { icon: FileSpreadsheet, color: 'bg-teal-50 text-teal-700 border border-teal-200/70', target: 'sheets' },
                          Whiteboard: { icon: Shapes, color: 'bg-amber-50 text-amber-700 border border-amber-200/70', target: 'artifacts' },
                          Dashboard: { icon: LayoutDashboard, color: 'bg-purple-50 text-[#7C69EF] border border-purple-200/70', target: 'projects' },
                          'Live Artifact': { icon: Zap, color: 'bg-pink-50 text-pink-700 border border-pink-200/70', target: 'artifacts' },
                        }[item.type] || { icon: FileText, color: 'bg-slate-100 text-slate-700', target: 'artifacts' };

                        const ItemIcon = typeMeta.icon;

                        return (
                          <div
                            key={item.id}
                            onClick={() => navigateTo(typeMeta.target)}
                            className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 hover:border-indigo-300 shadow-2xs hover:shadow-md transition cursor-pointer flex flex-col justify-between group"
                          >
                            <div className="flex items-start justify-between gap-2 mb-3">
                              <div className={`w-8 h-8 rounded-xl ${typeMeta.color} flex items-center justify-center`}>
                                <ItemIcon className="w-4 h-4" />
                              </div>
                              <span className={`text-[10px] font-bold px-2.5 py-0.5 rounded-full ${typeMeta.color}`}>
                                {item.type}
                              </span>
                            </div>
                            <div>
                              <h4 className="text-xs font-bold text-slate-900 mb-1 group-hover:text-[#635BFF] transition">
                                {item.title}
                              </h4>
                              <p className="text-[10px] text-slate-400">Updated {item.updated}</p>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </>
              )}
            </div>
          )}

          {/* VIEW 2: PROJECTS GRID / LIST */}
          {activeView === 'projects' && (
            <div className="flex-1 p-5 sm:p-7" style={UNIFIED_CANVAS_BG}>
              <div className="flex flex-wrap items-center justify-between gap-3 mb-5">
                <div className="flex items-center gap-2.5">
                  <button
                    onClick={handleBack}
                    className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                  >
                    <ArrowRight className="w-4 h-4 rotate-180" />
                  </button>
                  <h1 className="text-lg font-bold text-slate-900">Projects</h1>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    onClick={() => setIsNewProjectModalOpen(true)}
                    className="flex items-center gap-1.5 bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-3.5 py-2 rounded-xl shadow-xs shadow-indigo-500/20 transition cursor-pointer"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    <span>New Project</span>
                  </button>

                  <div className="flex items-center bg-white/90 border border-indigo-100 rounded-xl p-0.5 shadow-2xs">
                    <button
                      onClick={() => setProjectLayout('list')}
                      className={`p-1.5 rounded-lg transition ${
                        projectLayout === 'list' ? 'bg-indigo-50 text-[#635BFF]' : 'text-slate-400'
                      }`}
                    >
                      <List className="w-3.5 h-3.5" />
                    </button>
                    <button
                      onClick={() => setProjectLayout('grid')}
                      className={`p-1.5 rounded-lg transition ${
                        projectLayout === 'grid' ? 'bg-indigo-50 text-[#635BFF]' : 'text-slate-400'
                      }`}
                    >
                      <LayoutGrid className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              </div>

              {/* Filter Tabs */}
              <div className="inline-flex items-center gap-1.5 bg-white/85 backdrop-blur-md p-1.5 rounded-2xl border border-white shadow-2xs mb-6">
                {['All', 'Active', 'Archived'].map((tab) => (
                  <button
                    key={tab}
                    onClick={() => setProjectFilter(tab)}
                    className={`px-3.5 py-1 rounded-xl text-xs font-semibold transition cursor-pointer ${
                      projectFilter === tab
                        ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80 shadow-2xs'
                        : 'text-slate-600 hover:bg-slate-100/70'
                    }`}
                  >
                    {tab}
                  </button>
                ))}
              </div>

              {isNewProjectModalOpen && (
                <form
                  onSubmit={handleCreateProject}
                  className="mb-5 bg-white/95 p-4 rounded-2xl border border-indigo-200 shadow-sm flex flex-wrap items-center gap-3"
                >
                  <input
                    type="text"
                    value={newProjectTitle}
                    onChange={(e) => setNewProjectTitle(e.target.value)}
                    placeholder="Enter project name (e.g. Dubai Relocation)..."
                    className="flex-1 min-w-[200px] text-xs border border-indigo-100 rounded-xl px-3 py-2 focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                    autoFocus
                  />
                  <button
                    type="submit"
                    className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white text-xs font-semibold px-4 py-2 rounded-xl"
                  >
                    Create
                  </button>
                  <button
                    type="button"
                    onClick={() => setIsNewProjectModalOpen(false)}
                    className="text-xs text-slate-500 hover:text-slate-700 px-2 py-2"
                  >
                    Cancel
                  </button>
                </form>
              )}

              {/* Projects Grid */}
              <div
                className={
                  projectLayout === 'grid'
                    ? 'grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-3 gap-4'
                    : 'flex flex-col gap-3'
                }
              >
                {projects
                  .filter((p) => projectFilter === 'All' || p.status === projectFilter)
                  .map((proj) => {
                    const ProjIcon = proj.icon;
                    return (
                      <div
                        key={proj.id}
                        onClick={() => navigateTo('tasks')}
                        className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 hover:border-indigo-300 shadow-2xs hover:shadow-md transition cursor-pointer flex flex-col justify-between group"
                      >
                        <div>
                          <div className={`w-9 h-9 rounded-xl ${proj.color} flex items-center justify-center mb-3.5`}>
                            <ProjIcon className="w-4 h-4" />
                          </div>
                          <h3 className="text-sm font-bold text-slate-900 mb-1 group-hover:text-[#635BFF] transition">
                            {proj.title}
                          </h3>
                          <p className="text-[11px] text-slate-500 mb-4">
                            {proj.tasks} tasks · {proj.members} {proj.members === 1 ? 'member' : 'members'}
                          </p>
                        </div>

                        <div className="flex items-center gap-3">
                          <div className="flex-1 h-1.5 bg-indigo-50 rounded-full overflow-hidden">
                            <div
                              className={`h-full ${proj.barColor} rounded-full transition-all duration-500`}
                              style={{ width: `${proj.progress}%` }}
                            />
                          </div>
                          <span className="text-[11px] font-semibold text-slate-600">
                            {proj.progress}%
                          </span>
                        </div>
                      </div>
                    );
                  })}
              </div>
            </div>
          )}

          {/* VIEW 3: AI ASSISTANT CHAT */}
          {activeView === 'ai-chat' && (
            <div className="flex-1 flex flex-col justify-between p-4 sm:p-6" style={UNIFIED_CANVAS_BG}>
              <div className="flex items-center justify-between pb-3 border-b border-indigo-100/80">
                <div className="flex items-center gap-2.5">
                  <button
                    onClick={handleBack}
                    className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                  >
                    <ArrowRight className="w-4 h-4 rotate-180" />
                  </button>
                  <Sparkles className="w-4 h-4 text-[#635BFF]" />
                  <div>
                    <h1 className="text-base font-bold text-slate-900 leading-tight">
                      {activeChatThread.title}
                    </h1>
                    <p className="text-[11px] text-slate-500">{activeChatThread.subtitle}</p>
                  </div>
                </div>
                <button
                  onClick={() => navigateTo('tasks')}
                  className="text-xs font-semibold text-[#635BFF] bg-white/90 hover:bg-white border border-indigo-100 px-3 py-1.5 rounded-xl shadow-2xs transition"
                >
                  Export Plan to Tasks →
                </button>
              </div>

              {/* Chat Thread */}
              <div className="flex-1 overflow-y-auto py-5 space-y-5 max-w-3xl w-full mx-auto">
                {chatMessages.map((msg) =>
                  msg.sender === 'user' ? (
                    <div key={msg.id} className="flex flex-col items-end">
                      <div className="bg-gradient-to-r from-[#EEF0FF] to-indigo-50 border border-indigo-100 text-slate-800 text-xs sm:text-[13px] font-medium px-4 py-3 rounded-2xl rounded-tr-sm max-w-md shadow-2xs">
                        {msg.text}
                      </div>
                      <div className="flex items-center gap-2 mt-1 px-1 text-[10px] font-medium text-slate-400">
                        <span>{msg.sentAt || '12:14 PM'}</span>
                        <span>·</span>
                        <span className="font-mono text-slate-500">
                          {msg.inputTokens || '312 input tokens'}
                        </span>
                      </div>
                    </div>
                  ) : (
                    <div key={msg.id} className="flex items-start gap-3">
                      <div className="w-7 h-7 rounded-xl bg-white border border-indigo-100 flex items-center justify-center shrink-0 mt-0.5 shadow-2xs">
                        <WokSpaceLogo className="w-5 h-4" />
                      </div>
                      <div className="flex-1 space-y-3 text-xs sm:text-[13px] text-slate-700 leading-relaxed bg-white/90 backdrop-blur-xs p-4 rounded-2xl border border-indigo-100/80 shadow-2xs">
                        {msg.thinking && (() => {
                          const isThinkingOpen = expandedThinkingIds[msg.id] !== false;
                          return (
                            <div className="bg-[#FAF9FE] border border-indigo-100/90 rounded-xl overflow-hidden text-slate-600 select-text">
                              <button
                                type="button"
                                onClick={() =>
                                  setExpandedThinkingIds((prev) => ({
                                    ...prev,
                                    [msg.id]: !isThinkingOpen
                                  }))
                                }
                                className="w-full px-3.5 py-2.5 flex items-center justify-between text-left hover:bg-indigo-50/50 transition cursor-pointer"
                              >
                                <div>
                                  <div className="flex items-center gap-1.5 text-[11px] font-semibold text-[#635BFF]">
                                    <Clock className="w-3 h-3 text-[#635BFF]" />
                                    <span>{msg.thinking.durationLabel}</span>
                                    <span className="text-[9px] uppercase tracking-wider bg-indigo-100/70 text-[#635BFF] px-1.5 py-0.2 rounded-full">
                                      Read-only
                                    </span>
                                  </div>
                                  <div className="flex items-center gap-1.5 text-xs font-medium text-slate-700 mt-0.5">
                                    <Terminal className="w-3.5 h-3.5 text-slate-400 shrink-0" />
                                    <span>{msg.thinking.summaryLabel}</span>
                                    {isThinkingOpen ? (
                                      <ChevronUp className="w-3.5 h-3.5 text-slate-400" />
                                    ) : (
                                      <ChevronDown className="w-3.5 h-3.5 text-slate-400" />
                                    )}
                                  </div>
                                </div>
                              </button>

                              {isThinkingOpen && (
                                <div className="px-3.5 pb-3 pt-1.5 border-t border-indigo-100/70 space-y-2 max-h-60 overflow-y-auto font-mono text-[11px] text-slate-600">
                                  {msg.thinking.steps.map((step, sIdx) => {
                                    const StepIcon =
                                      step.kind === 'cmd'
                                        ? Terminal
                                        : step.kind === 'file'
                                        ? FileText
                                        : step.kind === 'progress'
                                        ? Check
                                        : Puzzle;
                                    return (
                                      <div key={sIdx} className="flex items-start gap-2 leading-snug">
                                        <StepIcon className="w-3.5 h-3.5 text-[#635BFF]/70 shrink-0 mt-0.5" />
                                        <span className="break-words">{step.text}</span>
                                      </div>
                                    );
                                  })}
                                </div>
                              )}
                            </div>
                          );
                        })()}

                        {msg.realText != null ? (
                          <div className="md text-slate-700" dangerouslySetInnerHTML={{ __html: md(msg.realText || '') + (msg.streaming ? '<span class="cursor"></span>' : '') }} />
                        ) : (
                          <>
                            <p className="font-medium text-slate-900">{msg.intro}</p>
                            {msg.sections?.map((sec, idx) => (
                              <div key={idx} className="space-y-1">
                                <p className="font-bold text-slate-900">{sec.title}</p>
                                <ul className="list-disc pl-5 space-y-1 text-slate-600">
                                  {sec.bullets.map((b, bIdx) => (
                                    <li key={bIdx}>{b}</li>
                                  ))}
                                </ul>
                              </div>
                            ))}
                          </>
                        )}

                        <div className="flex flex-wrap items-center gap-2 pt-1.5 border-t border-indigo-50 text-[10px] font-medium text-slate-400">
                          <span>{msg.sentAt || '12:18 PM'}</span>
                          <span>·</span>
                          <span className="inline-flex items-center gap-1 text-[#635BFF] font-semibold">
                            <Sparkles className="w-2.5 h-2.5" />
                            <span>{msg.modelUsed || selectedModel}</span>
                          </span>
                          <span>·</span>
                          <span className="font-mono text-slate-500">
                            {msg.outputTokens || '940 output tokens'}
                          </span>
                        </div>
                      </div>
                    </div>
                  )
                )}
              </div>

              {/* Bottom Chat Composer */}
              <div className="max-w-3xl w-full mx-auto pt-2">
                <form
                  onSubmit={handleSendChat}
                  className="bg-white rounded-full border border-indigo-100/90 shadow-md shadow-indigo-500/5 px-4 py-2 flex items-center gap-2"
                >
                  <input
                    type="text"
                    value={chatInput}
                    onChange={(e) => setChatInput(e.target.value)}
                    placeholder="Ask me anything..."
                    className="flex-1 text-xs sm:text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none bg-transparent"
                  />
                  <button
                    type="submit"
                    className="w-8 h-8 rounded-full bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white flex items-center justify-center transition cursor-pointer shrink-0 shadow-xs"
                  >
                    <Send className="w-3.5 h-3.5" />
                  </button>
                </form>

                {renderModelEffortApprovalBar('chat')}
              </div>
            </div>
          )}

          {/* VIEW 4: TASKS KANBAN BOARD */}
          {activeView === 'tasks' && (
            <div className="flex-1 p-5 sm:p-6 flex flex-col" style={UNIFIED_CANVAS_BG}>
              <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
                <div className="flex items-center gap-2.5">
                  <button
                    onClick={handleBack}
                    className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                  >
                    <ArrowRight className="w-4 h-4 rotate-180" />
                  </button>
                  <h1 className="text-lg font-bold text-slate-900">Tasks</h1>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    onClick={() => setIsAddingTask(true)}
                    className="flex items-center gap-1 bg-white/90 border border-indigo-100 hover:bg-white text-slate-700 text-xs font-medium px-3 py-1.5 rounded-xl shadow-2xs"
                  >
                    <Plus className="w-3.5 h-3.5 text-[#635BFF]" />
                    <span>Board</span>
                  </button>
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 mb-5">
                <div className="flex items-center gap-2">
                  <span className="inline-flex items-center gap-1.5 bg-white/90 border border-indigo-100 px-3 py-1.5 rounded-xl text-xs font-medium text-slate-700 shadow-2xs">
                    <SlidersHorizontal className="w-3 h-3 text-[#635BFF]" />
                    <span>All</span>
                    <ChevronDown className="w-3 h-3 text-slate-400" />
                  </span>
                  <span className="inline-flex items-center gap-1.5 bg-white/90 border border-indigo-100 px-3 py-1.5 rounded-xl text-xs font-medium text-slate-700 shadow-2xs">
                    <LayoutGrid className="w-3 h-3 text-[#635BFF]" />
                    <span>Board</span>
                    <ChevronDown className="w-3 h-3 text-slate-400" />
                  </span>
                </div>

                <button
                  onClick={() => setIsAddingTask(!isAddingTask)}
                  className="flex items-center gap-1.5 bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-3.5 py-1.5 rounded-xl shadow-xs shadow-indigo-500/20 transition cursor-pointer"
                >
                  <Plus className="w-3.5 h-3.5" />
                  <span>New Task</span>
                </button>
              </div>

              {isAddingTask && (
                <form onSubmit={handleAddTask} className="mb-4 flex gap-2">
                  <input
                    type="text"
                    value={newTaskInput}
                    onChange={(e) => setNewTaskInput(e.target.value)}
                    placeholder="Enter new task title..."
                    className="flex-1 bg-white border border-indigo-200 rounded-xl px-3 py-2 text-xs focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                    autoFocus
                  />
                  <button
                    type="submit"
                    className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white text-xs font-semibold px-4 py-2 rounded-xl"
                  >
                    Add
                  </button>
                </form>
              )}

              {/* 3-Column Kanban Board */}
              <div className="grid grid-cols-1 md:grid-cols-3 gap-4 flex-1">
                {[
                  { key: 'todo', label: 'To Do', count: tasks.filter((t) => t.status === 'todo').length },
                  { key: 'inprogress', label: 'In Progress', count: tasks.filter((t) => t.status === 'inprogress').length },
                  { key: 'done', label: 'Done', count: tasks.filter((t) => t.status === 'done').length },
                ].map((col) => (
                  <div key={col.key} className="bg-white/60 backdrop-blur-xs border border-white rounded-2xl p-3 flex flex-col gap-2.5 shadow-2xs">
                    <div className="flex items-center justify-between px-1">
                      <div className="flex items-center gap-2">
                        <span className="text-xs font-bold text-slate-800">{col.label}</span>
                        <span className="text-[11px] font-bold text-[#635BFF] bg-indigo-50 px-2 py-0.2 rounded-full">
                          {col.count}
                        </span>
                      </div>
                      <button
                        onClick={() => setIsAddingTask(true)}
                        className="text-slate-400 hover:text-[#635BFF]"
                      >
                        <Plus className="w-3.5 h-3.5" />
                      </button>
                    </div>

                    <div className="space-y-2.5">
                      {tasks
                        .filter((t) => t.status === col.key)
                        .map((task) => {
                          const badgeStyle =
                            task.priority === 'High'
                              ? 'bg-rose-50 text-rose-600 border border-rose-200/70'
                              : task.priority === 'Medium'
                              ? 'bg-amber-50 text-amber-700 border border-amber-200/70'
                              : task.priority === 'Low'
                              ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/70'
                              : 'bg-emerald-50 text-emerald-700 border border-emerald-200/70';

                          return (
                            <div
                              key={task.id}
                              onClick={() => cycleTaskStatus(task.id)}
                              title="Click to move task to next stage"
                              className="bg-white rounded-xl p-3 border border-indigo-100/80 hover:border-indigo-300 shadow-2xs hover:shadow-sm transition cursor-pointer group"
                            >
                              <div className="flex items-start justify-between gap-2 mb-2.5">
                                <p className="text-xs font-semibold text-slate-800 leading-snug group-hover:text-[#635BFF] transition">
                                  {task.title}
                                </p>
                                <ArrowRight className="w-3 h-3 text-slate-300 group-hover:text-[#635BFF] shrink-0 mt-0.5 transition" />
                              </div>

                              <div className="flex items-center justify-between">
                                <span className={`inline-flex items-center gap-1 text-[10px] font-semibold px-2 py-0.5 rounded-full ${badgeStyle}`}>
                                  {task.priority === 'Done' && <CheckCircle2 className="w-2.5 h-2.5" />}
                                  <span>{task.priority}</span>
                                </span>
                                {task.status !== 'done' && (
                                  <span className="text-[10px] text-slate-400 font-medium">
                                    {task.date}
                                  </span>
                                )}
                              </div>
                            </div>
                          );
                        })}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* VIEW 5: SHEETS SPREADSHEET */}
          {activeView === 'sheets' && (
            <div className="flex-1 flex flex-col p-5 sm:p-6" style={UNIFIED_CANVAS_BG}>
              <div className="flex items-center justify-between mb-4">
                <div className="flex items-center gap-2.5">
                  <button
                    onClick={handleBack}
                    className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                  >
                    <ArrowRight className="w-4 h-4 rotate-180" />
                  </button>
                  <h1 className="text-lg font-bold text-slate-900">Sheets</h1>
                </div>
              </div>

              <div className="bg-white/95 rounded-2xl border border-indigo-100/90 shadow-xs flex-1 flex flex-col overflow-hidden">
                {/* Spreadsheet Toolbar */}
                <div className="flex flex-wrap items-center gap-2 p-3 border-b border-indigo-100/70">
                  <button
                    onClick={addSheetRow}
                    className="flex items-center gap-1.5 bg-indigo-50 hover:bg-indigo-100 text-[#635BFF] text-xs font-semibold px-3 py-1.5 rounded-xl transition cursor-pointer"
                  >
                    <Plus className="w-3.5 h-3.5" />
                    <span>New Sheet / Row</span>
                  </button>
                  <div className="h-4 w-px bg-indigo-100 mx-1" />
                  <button className="p-1.5 text-slate-500 hover:bg-indigo-50/70 rounded-lg">
                    <Undo2 className="w-3.5 h-3.5" />
                  </button>
                  <button className="p-1.5 text-slate-500 hover:bg-indigo-50/70 rounded-lg">
                    <Redo2 className="w-3.5 h-3.5" />
                  </button>
                  <span className="text-xs font-medium text-slate-600 px-2 py-1 rounded-lg hover:bg-indigo-50/70 cursor-pointer">
                    100% ▾
                  </span>
                </div>

                {/* Formula Bar */}
                <div className="flex items-center gap-2 px-3.5 py-2 bg-[#FAF9FE] border-b border-indigo-100/70 text-xs">
                  <span className="font-serif italic font-bold text-[#635BFF]">fx</span>
                  <div className="h-3.5 w-px bg-indigo-100" />
                  <span className="text-slate-600 font-mono">
                    {sheetRows.find((r) => r.id === selectedCell.row)?.[selectedCell.col] || 'Keeta'}
                  </span>
                </div>

                {/* Spreadsheet Grid */}
                <div className="overflow-x-auto flex-1">
                  <table className="w-full text-left border-collapse text-xs">
                    <thead>
                      <tr className="bg-indigo-50/40 border-b border-indigo-100/80 text-slate-500 font-semibold">
                        <th className="w-10 py-2.5 px-3 border-r border-indigo-100/70 text-center">#</th>
                        <th className="py-2.5 px-3 border-r border-indigo-100/70">A · Company</th>
                        <th className="py-2.5 px-3 border-r border-indigo-100/70">B · Role</th>
                        <th className="py-2.5 px-3 border-r border-indigo-100/70">C · Location</th>
                        <th className="py-2.5 px-3 border-r border-indigo-100/70">D · Apply Date</th>
                        <th className="py-2.5 px-3">E · Status</th>
                      </tr>
                    </thead>
                    <tbody>
                      {sheetRows.map((row, idx) => {
                        const statusColors =
                          row.status === 'Applied'
                            ? 'bg-emerald-50 text-emerald-700 border border-emerald-200/80'
                            : row.status === 'Interview'
                            ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/80'
                            : 'bg-amber-50 text-amber-700 border border-amber-200/80';

                        return (
                          <tr key={row.id} className="border-b border-indigo-50 hover:bg-indigo-50/40">
                            <td className="py-2.5 px-3 border-r border-indigo-100/70 text-center text-slate-400 bg-[#FAF9FE]">
                              {idx + 1}
                            </td>
                            <td
                              onClick={() => setSelectedCell({ row: row.id, col: 'company' })}
                              className="py-2.5 px-3 border-r border-indigo-100/70 font-semibold text-slate-800 cursor-cell"
                            >
                              {row.company}
                            </td>
                            <td
                              onClick={() => setSelectedCell({ row: row.id, col: 'role' })}
                              className="py-2.5 px-3 border-r border-indigo-100/70 text-slate-700 cursor-cell"
                            >
                              {row.role}
                            </td>
                            <td
                              onClick={() => setSelectedCell({ row: row.id, col: 'location' })}
                              className="py-2.5 px-3 border-r border-indigo-100/70 text-slate-600 cursor-cell"
                            >
                              {row.location}
                            </td>
                            <td
                              onClick={() => setSelectedCell({ row: row.id, col: 'applyDate' })}
                              className="py-2.5 px-3 border-r border-indigo-100/70 text-slate-600 cursor-cell"
                            >
                              {row.applyDate}
                            </td>
                            <td className="py-2.5 px-3">
                              <button
                                onClick={() => cycleSheetStatus(row.id)}
                                title="Click to cycle status"
                                className={`px-2.5 py-0.5 rounded-full text-[11px] font-semibold cursor-pointer transition ${statusColors}`}
                              >
                                {row.status}
                              </button>
                            </td>
                          </tr>
                        );
                      })}
                      {[5, 6, 7].map((emptyNum) => (
                        <tr key={emptyNum} className="border-b border-indigo-50/70 h-9">
                          <td className="py-2 px-3 border-r border-indigo-100/70 text-center text-slate-400 bg-[#FAF9FE]">
                            {emptyNum}
                          </td>
                          <td className="border-r border-indigo-100/70" />
                          <td className="border-r border-indigo-100/70" />
                          <td className="border-r border-indigo-100/70" />
                          <td className="border-r border-indigo-100/70" />
                          <td />
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          )}

          {/* VIEW 6: FILES EXPLORER */}
          {activeView === 'files' && (
            <div className="flex-1 flex flex-col p-5 sm:p-6" style={UNIFIED_CANVAS_BG}>
              <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
                <div className="flex items-center gap-2">
                  <button
                    onClick={handleBack}
                    className="p-1.5 rounded-lg bg-white/80 hover:bg-white border border-indigo-100/80 text-slate-600 transition"
                  >
                    <ArrowRight className="w-4 h-4 rotate-180" />
                  </button>
                  <h1 className="text-lg font-bold text-slate-900">Files</h1>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    onClick={handleAddMockFile}
                    className="flex items-center gap-1.5 bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-xs font-semibold px-3.5 py-1.5 rounded-xl shadow-xs shadow-indigo-500/20 transition cursor-pointer"
                  >
                    <Upload className="w-3.5 h-3.5" />
                    <span>Upload</span>
                  </button>
                  <button
                    onClick={handleAddMockFile}
                    className="flex items-center gap-1.5 bg-white/90 border border-indigo-100 hover:bg-white text-slate-700 text-xs font-medium px-3 py-1.5 rounded-xl shadow-2xs"
                  >
                    <FolderPlus className="w-3.5 h-3.5 text-[#635BFF]" />
                    <span>New Folder</span>
                  </button>
                </div>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-3 bg-white/90 backdrop-blur-md p-2.5 rounded-2xl border border-indigo-100/80 mb-4 shadow-2xs">
                <div className="flex items-center gap-1.5 text-xs text-slate-500 px-1">
                  <span>Local Folders</span>
                  <ChevronRight className="w-3.5 h-3.5" />
                  <span className="font-semibold text-[#635BFF]">{activeFolder}</span>
                </div>

                <div className="relative w-full sm:w-52">
                  <Search className="w-3.5 h-3.5 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2" />
                  <input
                    type="text"
                    value={fileSearch}
                    onChange={(e) => setFileSearch(e.target.value)}
                    placeholder="Search files..."
                    className="w-full bg-[#FAF9FE] border border-indigo-100 rounded-xl pl-8 pr-3 py-1 text-xs focus:outline-none focus:ring-2 focus:ring-[#635BFF]"
                  />
                </div>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-4 gap-4 flex-1">
                <div className="bg-white/95 rounded-2xl p-3 border border-indigo-100/80 space-y-4 shadow-2xs">
                  <div>
                    <p className="text-[11px] font-bold text-slate-400 uppercase tracking-wider px-2 mb-1.5">
                      Quick Access
                    </p>
                    {[
                      { name: 'Documents', icon: FileText },
                      { name: 'Downloads', icon: Download },
                      { name: 'Desktop', icon: Monitor },
                      { name: 'Pictures', icon: ImageIcon },
                    ].map((qa) => {
                      const QIcon = qa.icon;
                      const active = activeFolder === qa.name;
                      return (
                        <button
                          key={qa.name}
                          onClick={() => setActiveFolder(qa.name)}
                          className={`w-full flex items-center gap-2 px-2.5 py-1.5 rounded-xl text-xs font-medium transition ${
                            active
                              ? 'bg-indigo-50 text-[#635BFF] font-semibold'
                              : 'text-slate-600 hover:bg-indigo-50/50'
                          }`}
                        >
                          <QIcon className="w-3.5 h-3.5" />
                          <span>{qa.name}</span>
                        </button>
                      );
                    })}
                  </div>

                  <div className="pt-3 border-t border-indigo-50">
                    <p className="text-[11px] font-bold text-slate-400 uppercase tracking-wider px-2 mb-1.5">
                      This PC
                    </p>
                    <button
                      onClick={() => setActiveFolder('C: Drive')}
                      className="w-full flex items-center gap-2 px-2.5 py-1.5 rounded-xl text-xs font-medium text-slate-600 hover:bg-indigo-50/50"
                    >
                      <HardDrive className="w-3.5 h-3.5 text-[#635BFF]" />
                      <span>C: Drive</span>
                    </button>
                  </div>
                </div>

                <div className="md:col-span-3 bg-white/95 rounded-2xl border border-indigo-100/80 overflow-hidden shadow-2xs">
                  <table className="w-full text-left text-xs">
                    <thead>
                      <tr className="border-b border-indigo-100/70 text-slate-400 font-semibold bg-[#FAF9FE]">
                        <th className="py-2.5 px-4">Name</th>
                        <th className="py-2.5 px-3">Type</th>
                        <th className="py-2.5 px-3">Modified</th>
                        <th className="py-2.5 px-4 text-right">Size</th>
                      </tr>
                    </thead>
                    <tbody>
                      {filesList
                        .filter((f) =>
                          f.name.toLowerCase().includes(fileSearch.toLowerCase())
                        )
                        .map((file) => (
                          <tr
                            key={file.id}
                            onClick={() => navigateTo('ai-chat')}
                            className="border-b border-indigo-50/70 hover:bg-indigo-50/40 transition cursor-pointer"
                          >
                            <td className="py-3 px-4 font-medium text-slate-800 flex items-center gap-2.5">
                              {file.type === 'Folder' ? (
                                <Folder className={`w-4 h-4 ${file.iconColor}`} />
                              ) : (
                                <File className={`w-4 h-4 ${file.iconColor}`} />
                              )}
                              <span>{file.name}</span>
                            </td>
                            <td className="py-3 px-3 text-slate-500">{file.type}</td>
                            <td className="py-3 px-3 text-slate-500">{file.modified}</td>
                            <td className="py-3 px-4 text-right text-slate-500 font-mono text-[11px]">
                              {file.size}
                            </td>
                          </tr>
                        ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          )}
        </main>

        {/* ==================== RIGHT BUILT-IN BROWSER & ARTIFACTS PANE ==================== */}
        {isRightSidebarOpen && (
          <>
          <div
            onMouseDown={(e) => { resizingRef.current = true; document.body.style.cursor = 'col-resize'; document.body.style.userSelect = 'none'; e.preventDefault(); }}
            className="hidden md:block w-1.5 cursor-col-resize hover:bg-indigo-200/70 active:bg-indigo-300/80 transition-colors shrink-0"
            title="Drag to resize panel"
          />
          <aside style={{ width: rightPanelWidth }} className="hidden md:flex bg-[#F8F9FC] border-l border-indigo-100/80 flex-col justify-between p-3.5 overflow-y-auto shrink-0">
            <div className="space-y-3">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2 text-xs font-bold text-slate-800">
                  <Globe className="w-4 h-4 text-[#635BFF]" />
                  <span>Built-in Browser</span>
                </div>
                <div className="flex items-center gap-1.5 text-slate-400">
                  <button
                    onClick={() => setLinkedInSignedIn(!linkedInSignedIn)}
                    className="p-1 hover:text-[#635BFF] rounded"
                    title="Open in External Window"
                  >
                    <ExternalLink className="w-3.5 h-3.5" />
                  </button>
                  <button
                    onClick={() => setIsRightSidebarOpen(false)}
                    className="p-1 hover:text-[#635BFF] rounded"
                    title="Close Browser"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              </div>

              {/* URL Bar */}
              <div className="flex items-center justify-between bg-white border border-indigo-100/90 rounded-full px-3 py-1.5 text-[11px] text-slate-600 shadow-2xs">
                <div className="flex items-center gap-1.5 truncate">
                  <Globe className="w-3 h-3 text-[#635BFF] shrink-0" />
                  <input
                    type="text"
                    value={browserUrl}
                    onChange={(e) => setBrowserUrl(e.target.value)}
                    className="bg-transparent focus:outline-none text-slate-700 w-full truncate"
                  />
                </div>
                <ChevronDown className="w-3 h-3 text-slate-400 shrink-0" />
              </div>

              {/* Embedded LinkedIn Web Viewport */}
              <div className="bg-white rounded-2xl border border-indigo-100/80 p-5 text-center shadow-2xs">
                <div className="w-9 h-9 rounded-lg bg-[#0A66C2] text-white font-extrabold text-lg flex items-center justify-center mx-auto mb-3 shadow-xs">
                  in
                </div>

                {!linkedInSignedIn ? (
                  <>
                    <h4 className="text-sm font-bold text-slate-900">Welcome back</h4>
                    <p className="text-[11px] text-slate-500 mt-0.5 mb-4">
                      Sign in to your LinkedIn account
                    </p>
                    <button
                      onClick={() => setLinkedInSignedIn(true)}
                      className="w-full bg-[#0A66C2] hover:bg-[#004182] text-white text-xs font-semibold py-2 rounded-full transition cursor-pointer shadow-xs"
                    >
                      Sign in
                    </button>
                    <p className="text-[10px] text-slate-400 mt-2.5">or</p>
                  </>
                ) : (
                  <div className="space-y-2.5">
                    <span className="inline-flex items-center gap-1 text-[11px] font-semibold text-emerald-600 bg-emerald-50 px-2.5 py-0.5 rounded-full">
                      <CheckCircle2 className="w-3 h-3" /> Connected as {userProfile.name}
                    </span>
                    <p className="text-xs font-semibold text-slate-800">
                      14 New Dubai Data & AI Roles Found
                    </p>
                    <button
                      onClick={() => navigateTo('sheets')}
                      className="w-full bg-indigo-50 hover:bg-indigo-100 text-[#635BFF] text-xs font-semibold py-1.5 rounded-xl transition cursor-pointer"
                    >
                      Sync Jobs to Sheets Tracker
                    </button>
                  </div>
                )}
              </div>

              {/* Sub-navigation Tabs */}
              <div className="flex items-center justify-between border-b border-indigo-100/80 pt-1">
                {[
                  { id: 'Work', icon: Sparkles },
                  { id: 'Agent', icon: Activity },
                  { id: 'Context', icon: Layers }
                ].map((tab) => {
                  const Icon = tab.icon;
                  const active = rightPanelTab === tab.id;
                  return (
                    <button
                      key={tab.id}
                      onClick={() => setRightPanelTab(tab.id)}
                      className={`flex items-center gap-1.5 pb-2 px-2 text-xs font-semibold transition relative cursor-pointer ${
                        active ? 'text-[#635BFF]' : 'text-slate-400 hover:text-slate-600'
                      }`}
                    >
                      <Icon className="w-3.5 h-3.5" />
                      <span>{tab.id}</span>
                      {active && (
                        <span className="absolute bottom-0 left-0 right-0 h-0.5 bg-[#635BFF] rounded-full" />
                      )}
                    </button>
                  );
                })}
              </div>

              {/* Work surfaces: real artifacts + sheets/docs links */}
              {rightPanelTab === 'Work' && (
                <div className="space-y-2">
                  <div className="flex gap-1.5">
                    <button onClick={() => navigateTo('sheets')} className="flex-1 text-[10px] font-semibold bg-white border border-indigo-100 rounded-lg py-1.5 hover:border-indigo-300">Sheets</button>
                    <button onClick={() => navigateTo('artifacts')} className="flex-1 text-[10px] font-semibold bg-white border border-indigo-100 rounded-lg py-1.5 hover:border-indigo-300">Docs</button>
                    <button onClick={() => navigateTo('artifacts')} className="flex-1 text-[10px] font-semibold bg-white border border-indigo-100 rounded-lg py-1.5 hover:border-indigo-300">Artifacts</button>
                  </div>
                  {realArtifacts.length === 0 && <p className="text-[11px] text-slate-400 px-1">No artifacts yet — run a task to produce some.</p>}
                  {realArtifacts.slice(0, 6).map((a, i) => (
                    <div key={i} onClick={() => navigateTo('artifacts')} className="bg-white rounded-xl p-2.5 border border-indigo-100/80 flex items-center gap-2 hover:border-indigo-300 cursor-pointer">
                      <div className="w-7 h-7 rounded-lg bg-gradient-to-br from-[#FF2E93] to-[#635BFF] text-white flex items-center justify-center shrink-0"><Sparkles className="w-3.5 h-3.5" /></div>
                      <div className="min-w-0"><p className="text-[11px] font-bold text-slate-800 truncate">{a.file}</p><p className="text-[9px] text-slate-400 truncate">{a.title}</p></div>
                    </div>
                  ))}
                </div>
              )}

              {/* Agent activity: real jobs, progress, goal & outputs */}
              {rightPanelTab === 'Agent' && (
                <div className="space-y-2">
                  <button onClick={() => navigateTo('ai-chat')} className="w-full text-[10px] font-semibold bg-white border border-indigo-100 rounded-lg py-1.5 hover:border-indigo-300">View chat, goal & outputs →</button>
                  {realJobs.length === 0 && <p className="text-[11px] text-slate-400 px-1">No agent runs yet.</p>}
                  {realJobs.slice(0, 6).map((j) => (
                    <div key={j.id} onClick={() => navigateTo('tasks')} className="bg-white rounded-xl p-2.5 border border-indigo-100/80 hover:border-indigo-300 cursor-pointer">
                      <div className="flex items-center justify-between gap-2"><p className="text-[11px] font-bold text-slate-800 truncate">{j.title || j.request}</p><span className="text-[9px] font-bold uppercase text-[#635BFF] shrink-0">{j.status}</span></div>
                      <p className="text-[9px] text-slate-400">QA loops: {j.qa_loops ?? 0}</p>
                    </div>
                  ))}
                </div>
              )}

              {/* Session context: memory, skills/tools, uploads, usage — real data */}
              {rightPanelTab === 'Context' && (
                <div className="space-y-2 text-[11px]">
                  <div className="bg-white rounded-xl p-2.5 border border-indigo-100/80">
                    <p className="font-bold text-slate-800 mb-1 flex items-center gap-1.5"><Layers className="w-3.5 h-3.5 text-[#635BFF]" /> Memory used / learned</p>
                    {realMemStats ? <p className="text-slate-500">{realMemStats.facts} facts · {realMemStats.preferences} prefs · {realMemStats.episodes} episodes · {realMemStats.edges} relations</p> : <p className="text-slate-400">…</p>}
                  </div>
                  <div className="bg-white rounded-xl p-2.5 border border-indigo-100/80">
                    <p className="font-bold text-slate-800 mb-1 flex items-center gap-1.5"><Puzzle className="w-3.5 h-3.5 text-[#635BFF]" /> Skills / tools used</p>
                    <p className="text-slate-500 truncate">{realTools.map((t) => t.name).join(', ') || '…'}</p>
                  </div>
                  <div className="bg-white rounded-xl p-2.5 border border-indigo-100/80">
                    <p className="font-bold text-slate-800 mb-1 flex items-center gap-1.5"><Folder className="w-3.5 h-3.5 text-[#635BFF]" /> Uploads · folders · links</p>
                    <p className="text-slate-400">Drop files, folders or links into chat to add context.</p>
                  </div>
                  <div className="bg-white rounded-xl p-2.5 border border-indigo-100/80">
                    <p className="font-bold text-slate-800 mb-1 flex items-center gap-1.5"><Activity className="w-3.5 h-3.5 text-[#635BFF]" /> Usage</p>
                    {realUsage.slice(0, 3).map((u, i) => (<p key={i} className="text-slate-500 truncate">{u.key}: {u.calls} calls · {u.input_tokens}→{u.output_tokens} tok</p>))}
                  </div>
                </div>
              )}
            </div>
          </aside>
          </>
        )}
      </div>
    </div>
  );
}