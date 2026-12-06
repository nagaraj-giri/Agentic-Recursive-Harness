import React, { useState } from 'react';
import { api, on } from './api';
import { md } from './md';
import RightPanel, { TopRightControls, Thumb, KIND, TYPE_LABEL } from './RightPanel';
import { DEFAULT_PANEL_STATE } from './types';
import Providers, { ModelMenu, useModelChoice, providerLabel } from './Providers';
import { SpaceView, SpaceForm, SpaceIcon, spacesApi } from './Spaces';
import { TasksPage } from './TasksPage';
import { PluginsBundlesView, ConnectorsCatalogView, LocalEngineAdvancedCard } from './ActivepiecesPanel';
import { ComposerPlusMenu } from './ComposerPlusMenu';
import {
  ComposerPalette,
  ComposerActiveChips,
  useComposerAssist,
  parseLeadingSlash,
  resolveMentionsPayload,
} from './ComposerAssist';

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
const ArrowUp = createIcon(<><path d="m5 12 7-7 7 7"/><path d="M12 19V5"/></>);
const ListChecks = createIcon(<><path d="m3 17 2 2 4-4"/><path d="m3 7 2 2 4-4"/><path d="M13 6h8"/><path d="M13 12h8"/><path d="M13 18h8"/></>);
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
const CopyIcon = createIcon(<><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></>);

/**
 * Musaid AI Logo Icon — iconic circular robot-chat-bubble mark styled with ClickUp × Dawn gradient
 */
const WokSpaceLogo = ({ className = "w-8 h-8" }) => {
  const gid = React.useId().replace(/:/g, '');
  return (
    <svg viewBox="0 0 64 64" fill="none" aria-hidden="true" className={className}>
      <defs>
        <linearGradient id={`musaid-g-${gid}`} x1="8" y1="6" x2="56" y2="58" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="#635BFF" />
          <stop offset="38%" stopColor="#A855F7" />
          <stop offset="74%" stopColor="#F43F82" />
          <stop offset="100%" stopColor="#F59E0B" />
        </linearGradient>
      </defs>
      <circle cx="32" cy="32" r="30" fill={`url(#musaid-g-${gid})`} />
      <circle cx="32" cy="32" r="28.75" stroke="rgba(255,255,255,0.28)" strokeWidth="1.5" />
      {/* Top antenna */}
      <rect x="30.8" y="12.5" width="2.4" height="5.5" rx="1.2" fill="#FFFFFF" />
      <circle cx="32" cy="11.2" r="2.7" fill="#FFFFFF" />
      {/* Side ear-pieces */}
      <rect x="13.5" y="27.2" width="3.6" height="10.2" rx="1.8" fill="#FFFFFF" />
      <rect x="46.9" y="27.2" width="3.6" height="10.2" rx="1.8" fill="#FFFFFF" />
      {/* Robot head + speech-bubble tail */}
      <path
        d="M32 17.5c9.2 0 15.8 6.4 15.8 14.5 0 8.1-6.6 14.3-15.8 14.3-1.4 0-2.8-.15-4.1-.45L22 51.2l1.6-6.9C20 41.9 16.2 37.4 16.2 32c0-8.1 6.6-14.5 15.8-14.5Z"
        fill="#FFFFFF"
      />
      {/* Visor */}
      <rect x="21.5" y="26.2" width="21" height="9.2" rx="3.2" fill={`url(#musaid-g-${gid})`} />
      {/* Eyes */}
      <circle cx="27.5" cy="30.8" r="2.1" fill="#FFFFFF" />
      <circle cx="36.5" cy="30.8" r="2.1" fill="#FFFFFF" />
      {/* Smile */}
      <path d="M26.2 38.2h11.6a5.8 5.8 0 0 1-11.6 0Z" fill={`url(#musaid-g-${gid})`} />
    </svg>
  );
};

// ClickUp × Dawn subtle atmospheric canvas shared across views
const UNIFIED_CANVAS_BG = {
  background: 'var(--m-aura)'
};

export default function App() {
  // Active primary navigation screen
  const [activeView, setActiveView] = useState('home');
  const [viewHistory, setViewHistory] = useState([{ view: 'home', threadId: null, spaceId: null }]);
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

  // Observability & Usage Timeframe (real backend data)
  const [obsTimeframe, setObsTimeframe] = useState('Week');
  const [obsUsage, setObsUsage] = useState([]);
  const [realTraces, setRealTraces] = useState([]);
  const [realAudit, setRealAudit] = useState(null);
  const reloadObs = React.useCallback(() => {
    const days = obsTimeframe === 'Day' ? 1 : obsTimeframe === 'Week' ? 7 : 30;
    api.usage('provider', days).then((v) => setObsUsage(v?.rows || [])).catch(() => {});
    api.traces(60).then((v) => setRealTraces(v || [])).catch(() => {});
    api.audit(50).then((v) => setRealAudit(v || null)).catch(() => {});
  }, [obsTimeframe]);
  React.useEffect(() => {
    if (activeView === 'settings' && settingsTab === 'observability') reloadObs();
  }, [activeView, settingsTab, reloadObs]);

  // Core Harness Markdown Files (persisted on disk via core_files_get / core_file_save)
  const [activeCoreFile, setActiveCoreFile] = useState('user.md');
  const [coreSavedNotice, setCoreSavedNotice] = useState(false);
  const [coreFiles, setCoreFiles] = useState({
    'user.md': '',
    'soul.md': '',
    'memory.md': '',
    'agent.md': '',
  });
  React.useEffect(() => {
    api.coreFilesGet().then((v) => { if (v && typeof v === 'object') setCoreFiles((prev) => ({ ...prev, ...v })); }).catch(() => {});
  }, []);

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
  // Real alerts: agent tasks, approvals, questions, chat replies, new outputs, memory. Persisted locally.
  const [agentNotifications, setAgentNotifications] = useState(() => {
    try { const v = JSON.parse(localStorage.getItem('arh.notifs.v2') || '[]'); return Array.isArray(v) ? v : []; } catch { return []; }
  });
  React.useEffect(() => { try { localStorage.setItem('arh.notifs.v2', JSON.stringify(agentNotifications.slice(0, 150))); } catch {} }, [agentNotifications]);
  const notify = React.useCallback((n) => setAgentNotifications((prev) => {
    if (n.key && prev.some((x) => x.key === n.key)) return prev;
    return [{ id: 'n-' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6), at: Date.now(), unread: true, ...n }, ...prev].slice(0, 150);
  }), []);
  const resolveNotification = (key, patch) => setAgentNotifications((prev) => prev.map((n) => (n.key === key ? { ...n, ...patch } : n)));
  const agoText = (ms) => {
    const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
    if (s < 60) return 'just now'; if (s < 3600) return `${Math.floor(s / 60)}m ago`; if (s < 86400) return `${Math.floor(s / 3600)}h ago`;
    return new Date(ms).toLocaleDateString([], { day: 'numeric', month: 'short' });
  };

  const unreadNotificationsCount = agentNotifications.filter((n) => n.unread).length;

  const markAllNotificationsRead = () => {
    setAgentNotifications((prev) => prev.map((n) => ({ ...n, unread: false })));
  };

  const handleNotificationAction = (notif) => {
    setAgentNotifications((prev) => prev.map((n) => (n.id === notif.id ? { ...n, unread: false } : n)));
    setIsNotificationsOpen(false);
    if (notif.threadId && chatThreads.some((t) => t.id === notif.threadId)) { setActiveChatThreadId(notif.threadId); navigateTo('ai-chat', { threadId: notif.threadId }); return; }
    if (notif.output) { openOutput(notif.output); return; }
    if (notif.jobId) { openPaneMode('overview'); return; }
    if (notif.targetView) navigateTo(notif.targetView);
  };

  const handleApproveNotification = async (e, notif, approve) => {
    e.stopPropagation();
    try {
      await api.decide(notif.approvalId, approve);
      resolveNotification(notif.key, { unread: false, requiresApproval: false, type: approve ? 'completed' : 'failed',
        badge: approve ? 'Approved' : 'Denied', detail: (approve ? 'You approved: ' : 'You denied: ') + notif.detail });
    } catch (err) {
      resolveNotification(notif.key, { error: String(err) });
    }
  };

  // Home Prompt Bar states
  const [activePromptTab, setActivePromptTab] = useState('Ask Anything');
  const [promptInput, setPromptInput] = useState('');
  React.useEffect(() => { autoResizeTextarea(homeInputRef.current, 240); }, [promptInput]);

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
  const [scheduledJobs, setScheduledJobs] = useState([]);
  const [proactiveItems, setProactiveItems] = useState([]);
  const [proactiveCfg, setProactiveCfg] = useState(null);
  const [proactiveScanning, setProactiveScanning] = useState(false);
  const localTz = () => { const tz = -new Date().getTimezoneOffset(); return (tz >= 0 ? '+' : '') + tz; };
  const reloadProactive = React.useCallback(() => {
    api.proactiveList('pending', 50).then((v) => setProactiveItems(v || [])).catch(() => {});
    api.proactiveConfigGet().then((v) => v && setProactiveCfg(v)).catch(() => {});
  }, []);
  const reloadSchedules = React.useCallback(() => { api.scheduleList().then((v) => setScheduledJobs(v || [])).catch(() => {}); reloadProactive(); }, [reloadProactive]);
  React.useEffect(() => {
    reloadSchedules();
    const subs = [
      on('schedule://run', () => reloadSchedules()),
      on('osar://job', () => reloadSchedules()),
      on('proactive://new', (p) => {
        reloadProactive();
        if (p?.title) notify({ key: 'pro-' + p.id, type: 'scheduled', badge: 'Proactive', title: p.title, detail: 'Open Scheduled → Proactive Inbox to approve or dismiss.', targetView: 'scheduled' });
      }),
    ];
    const t = setInterval(reloadSchedules, 20000);
    return () => { clearInterval(t); subs.forEach((p) => p.then((f) => f())); };
  }, [reloadSchedules, reloadProactive]);
  const ruleLabel = (r) => { const p = String(r || '').split(/\s+/); if (p[0] === 'every') return `Every ${p[1]} min`; if (p[0] === 'daily') return `Daily · ${p[1]}`; return r; };
  const fmtWhen = (ms) => (ms ? new Date(ms).toLocaleString([], { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) : '—');

  // Plugin Marketplace states
  const [pluginsTab, setPluginsTab] = useState('plugins');
  const [showMcpDrawer, setShowMcpDrawer] = useState(false);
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
  // Real MCP 2.0 servers & neural tool discovery
  const [mcpServers, setMcpServers] = useState([]);
  const [mcpDiscoverQ, setMcpDiscoverQ] = useState('');
  const [mcpDiscoverRes, setMcpDiscoverRes] = useState(null);
  const [mcpBusy, setMcpBusy] = useState(false);
  const [mcpForm, setMcpForm] = useState({ name: '', transport: 'http', url: '', command: '', args: '', clientId: '', scope: '' });
  const [arhMcpInfo, setArhMcpInfo] = useState(null);
  const [mcpCopied, setMcpCopied] = useState(false);
  const [trajStats, setTrajStats] = useState(null);
  const [embedderStatus, setEmbedderStatus] = useState(null);
  const [trajExportMsg, setTrajExportMsg] = useState('');
  const reloadMcp = React.useCallback(() => {
    api.mcpList().then((v) => setMcpServers(v || [])).catch(() => {});
    api.tools().then((v) => setRealTools(v || [])).catch(() => {});
    api.arhMcpServerInfo().then((v) => setArhMcpInfo(v)).catch(() => {});
  }, []);
  const reloadTrainingAndEmbedder = React.useCallback(() => {
    api.trajectoryStats().then((v) => setTrajStats(v)).catch(() => {});
    api.memEmbedderStatus().then((v) => setEmbedderStatus(v)).catch(() => {});
  }, []);
  React.useEffect(() => { reloadMcp(); reloadTrainingAndEmbedder(); }, [reloadMcp, reloadTrainingAndEmbedder]);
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
  const [modelChoice, setModelChoice] = useModelChoice();
  const selectedModel = modelChoice ? modelChoice.model : 'Automatic';
  const [selectedEffort, setSelectedEffort] = useState('Medium');
  const [approvalMode, setApprovalMode] = useState('Ask First');
  React.useEffect(() => { api.policyGet().then((v) => { if (v?.mode) setApprovalMode(v.mode); }).catch(() => {}); }, []);
  const chooseApprovalMode = (m) => { setApprovalMode(m); api.policySetMode(m).catch(() => {}); };
  const [openControlMenu, setOpenControlMenu] = useState(null);
  const [researchEnabled, setResearchEnabled] = useState(false);
  const [memoryEnabled, setMemoryEnabled] = useState(true);
  const [designSystem, setDesignSystem] = useState(null);
  const [attachedFiles, setAttachedFiles] = useState([]);
  const [copiedMsgId, setCopiedMsgId] = useState(null);
  const copyMessage = (id, text) => {
    const clean = String(text || '').trim();
    if (!clean) return;
    navigator.clipboard?.writeText(clean).catch(() => {});
    setCopiedMsgId(id);
    setTimeout(() => setCopiedMsgId((cur) => (cur === id ? null : cur)), 1500);
  };
  const attachLocalFiles = async (files) => {
    const items = await Promise.all(files.map(async (f) => {
      let text = '';
      if (f.size < 200_000 && (!f.type || f.type.startsWith('text/') || /\.(md|txt|json|ts|tsx|js|jsx|py|rs|css|html|csv|yml|yaml|toml)$/i.test(f.name))) {
        try { text = await f.text(); } catch {}
      }
      return { name: f.name, size: f.size, text };
    }));
    setAttachedFiles((prev) => [...prev, ...items]);
  };
  // Spaces (real, stored in ARH's local database)
  const [spacesList, setSpacesList] = useState([]);
  const [openSpaceId, setOpenSpaceId] = useState(null);
  const [isNewSpaceOpen, setIsNewSpaceOpen] = useState(false);
  const [spacesLoaded, setSpacesLoaded] = useState(false);
  const reloadSpaces = () => spacesApi.list().then((v) => { setSpacesList(v || []); setSpacesLoaded(true); return v || []; }).catch(() => []);
  // Keep the sidebar in step with the database: any create/edit/delete (from UI, chat or tests) and on window focus.
  React.useEffect(() => {
    reloadSpaces();
    const un = on('space://list', () => reloadSpaces());
    const onFocus = () => reloadSpaces();
    window.addEventListener('focus', onFocus);
    return () => { un.then((f) => f()); window.removeEventListener('focus', onFocus); };
  }, []);
  const openSpace = (id) => {
    // Re-check before opening: a stale sidebar entry must not lead to a dead page.
    reloadSpaces().then((list) => {
      if (list.some((s) => s.id === id)) { setOpenSpaceId(id); resetDraftPanel(); navigateTo('space', { spaceId: id }); }
      else { setOpenSpaceId(null); resetDraftPanel(); navigateTo('home', { spaceId: null, threadId: null }); }
    });
  };

  // Real chat threads, persisted locally (no demo content).
  const [chatThreads, setChatThreads] = useState([]);
  const [chatsLoaded, setChatsLoaded] = useState(false);
  const lastSavedRef = React.useRef(new Map());
  // Load chats from the database; migrate old localStorage threads once.
  React.useEffect(() => {
    let alive = true;
    (async () => {
      let rows = [];
      try { rows = (await api.chatLoadAll()) || []; } catch { rows = []; }
      let legacy = [];
      try { const v = JSON.parse(localStorage.getItem('arh.threads.v3') || '[]'); legacy = Array.isArray(v) ? v : []; } catch { legacy = []; }
      if (rows.length === 0 && legacy.length) {
        try { await api.chatSave(legacy); rows = legacy; localStorage.removeItem('arh.threads.v3'); } catch { rows = legacy; }
      } else if (legacy.length) { try { localStorage.removeItem('arh.threads.v3'); } catch {} }
      if (!alive) return;
      const clean = rows.map((t) => ({ ...t, messages: (t.messages || []).map((m) => ({ ...m, streaming: false })) }));
      clean.forEach((t) => lastSavedRef.current.set(t.id, JSON.stringify(t)));
      setChatThreads(clean);
      setChatsLoaded(true);
    })();
    return () => { alive = false; };
  }, []);
  const [activeChatThreadId, setActiveChatThreadId] = useState(null);
  const [expandedThinkingIds, setExpandedThinkingIds] = useState({});
  const [expandedUserMsgIds, setExpandedUserMsgIds] = useState({});
  const chatInputRef = React.useRef(null);
  const homeInputRef = React.useRef(null);
  const autoResizeTextarea = (el, maxH = 220) => {
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight, maxH)}px`;
  };
  React.useEffect(() => { autoResizeTextarea(chatInputRef.current, 220); }, [chatInput]);
  const homeAssist = useComposerAssist({
    text: promptInput,
    setText: setPromptInput,
    inputRef: homeInputRef,
    onEnableResearch: () => setResearchEnabled(true),
  });
  const chatAssist = useComposerAssist({
    text: chatInput,
    setText: setChatInput,
    inputRef: chatInputRef,
    onEnableResearch: () => setResearchEnabled(true),
  });
  React.useEffect(() => {
    try { localStorage.setItem('arh.thread.active', activeChatThreadId || ''); } catch {}
    chatAssist.setTrigger(null);
  }, [activeChatThreadId]);
  // Debounced save of only the threads that changed (never before the first load, never mid-stream).
  React.useEffect(() => {
    if (!chatsLoaded) return;
    const t = setTimeout(() => {
      const changed = [];
      for (const th of chatThreads) {
        if (th.messages?.some((m) => m.streaming)) continue;
        const s = JSON.stringify(th);
        if (lastSavedRef.current.get(th.id) !== s) changed.push([th, s]);
      }
      // Mark as saved only after the backend confirms, so a failed save is retried on the next change.
      if (changed.length) api.chatSave(changed.map(([th]) => th))
        .then(() => changed.forEach(([th, s]) => lastSavedRef.current.set(th.id, s)))
        .catch(() => {});
    }, 600);
    return () => clearTimeout(t);
  }, [chatThreads, chatsLoaded]);

  // A Space was deleted (here, elsewhere or by a test): its chats fall back to Home instead of pointing at nothing.
  React.useEffect(() => {
    if (!spacesLoaded) return; // never unlink before the real list has loaded
    const ids = new Set(spacesList.map((s) => s.id));
    if (chatThreads.some((t) => t.spaceId && !ids.has(t.spaceId))) {
      setChatThreads((prev) => prev.map((t) => t.spaceId && !ids.has(t.spaceId) ? { ...t, spaceId: null } : t));
    }
    if (openSpaceId && !ids.has(openSpaceId)) { setOpenSpaceId(null); if (activeView === 'space') navigateTo('home', { spaceId: null, threadId: null }); }
  }, [spacesList, spacesLoaded]);

  const activeChatThread = chatThreads.find((t) => t.id === activeChatThreadId) || null;
  const effectiveThread = activeView === 'ai-chat' ? activeChatThread : null;
  const chatMessages = activeChatThread?.messages || [];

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

  // Right Sidebar (Antigravity 2.0 Auxiliary Pane) states — per-chat scoped + clean New Chat draft
  const [draftPanelState, setDraftPanelState] = useState(() => ({ ...DEFAULT_PANEL_STATE }));
  const [draftSideQuestions, setDraftSideQuestions] = useState([]);
  const [draftModifiedFiles, setDraftModifiedFiles] = useState([]);
  const [draftSessionKey, setDraftSessionKey] = useState(0);
  const draftSessionRef = React.useRef(draftSessionKey);
  draftSessionRef.current = draftSessionKey;
  const [pendingBrowserNav, setPendingBrowserNav] = useState({ sessionKey: '', url: '' });
  const [isRightPaneExpanded, setIsRightPaneExpanded] = useState(false);
  const [topOverlayOpen, setTopOverlayOpen] = useState(false);
  const [rightOverlayOpen, setRightOverlayOpen] = useState(false);
  const [composerOverlayOpen, setComposerOverlayOpen] = useState(false);
  const [spaceOverlayOpen, setSpaceOverlayOpen] = useState(false);
  const [showArchivedChats, setShowArchivedChats] = useState(false);

  const activeSessionKey = effectiveThread ? effectiveThread.id : `draft-${draftSessionKey}`;
  const activePanelState = effectiveThread
    ? { ...DEFAULT_PANEL_STATE, ...(effectiveThread.panelState || {}) }
    : draftPanelState;
  const activeModifiedFiles = effectiveThread
    ? (effectiveThread.context?.modifiedFiles || [])
    : draftModifiedFiles;
  const activeSideQuestions = effectiveThread
    ? (effectiveThread.context?.sideQuestions || [])
    : draftSideQuestions;

  const resetDraftPanel = React.useCallback(() => {
    setDraftPanelState({ ...DEFAULT_PANEL_STATE });
    setDraftSideQuestions([]);
    setDraftModifiedFiles([]);
    setDraftSessionKey((k) => k + 1);
    setPendingBrowserNav({ sessionKey: '', url: '' });
  }, []);

  const patchPanelState = React.useCallback((patchOrFn, targetThreadId = effectiveThread?.id || null, targetDraftKey = draftSessionRef.current) => {
    if (targetThreadId) {
      setChatThreads((prev) => prev.map((th) => {
        if (th.id !== targetThreadId) return th;
        const cur = { ...DEFAULT_PANEL_STATE, ...(th.panelState || {}) };
        const nextPatch = typeof patchOrFn === 'function' ? patchOrFn(cur) : patchOrFn;
        return { ...th, panelState: { ...cur, ...nextPatch } };
      }));
    } else {
      if (targetDraftKey !== undefined && targetDraftKey !== null && targetDraftKey !== draftSessionRef.current) return;
      setDraftPanelState((prev) => {
        const nextPatch = typeof patchOrFn === 'function' ? patchOrFn(prev) : patchOrFn;
        return { ...prev, ...nextPatch };
      });
    }
  }, [effectiveThread?.id]);

  const openPaneMode = (mode) => { patchPanelState({ mode }); setIsRightSidebarOpen(true); };
  const openReviewFile = (path) => { patchPanelState({ mode: 'review', selectedDiffPath: path || null }); setIsRightSidebarOpen(true); };
  const openBrowserUrl = (url) => {
    const sk = effectiveThread ? effectiveThread.id : `draft-${draftSessionKey}`;
    patchPanelState({ mode: 'browser', browserUrl: url, browserOpen: true });
    setPendingBrowserNav({ sessionKey: sk, url });
    setIsRightSidebarOpen(true);
  };
  const openOutput = (item) => { patchPanelState({ viewing: item, mode: 'viewer' }); setIsRightSidebarOpen(true); };
  const openLocalFile = (localPath) => {
    const file = String(localPath || '').split(/[\\/]/).filter(Boolean).pop() || localPath;
    patchPanelState({ viewing: { localPath, file }, mode: 'viewer' });
    setIsRightSidebarOpen(true);
  };

  const addSideQuestion = React.useCallback((item, targetThreadId = effectiveThread?.id || null, targetDraftKey = draftSessionRef.current) => {
    if (targetThreadId) {
      setChatThreads((prev) => prev.map((th) => {
        if (th.id !== targetThreadId) return th;
        const ctx = { ...(th.context || {}) };
        ctx.sideQuestions = [...(ctx.sideQuestions || []), item].slice(-50);
        return { ...th, context: ctx };
      }));
    } else {
      if (targetDraftKey !== undefined && targetDraftKey !== null && targetDraftKey !== draftSessionRef.current) return;
      setDraftSideQuestions((prev) => [...prev, item].slice(-50));
    }
  }, [effectiveThread?.id]);

  const clearSideQuestions = React.useCallback(() => {
    const tid = effectiveThread?.id || null;
    if (tid) {
      setChatThreads((prev) => prev.map((th) => (
        th.id !== tid ? th : { ...th, context: { ...(th.context || {}), sideQuestions: [] } }
      )));
    } else {
      setDraftSideQuestions([]);
    }
  }, [effectiveThread?.id]);

  const clearModifiedFiles = React.useCallback(() => {
    const tid = effectiveThread?.id || null;
    if (tid) {
      api.modifiedFilesClear(tid).catch(() => {});
      setChatThreads((prev) => prev.map((th) => (
        th.id !== tid ? th : { ...th, context: { ...(th.context || {}), modifiedFiles: [] } }
      )));
      patchPanelState({ selectedDiffPath: null }, tid);
    } else {
      setDraftModifiedFiles([]);
      patchPanelState({ selectedDiffPath: null }, null);
    }
  }, [effectiveThread?.id, patchPanelState]);

  React.useEffect(() => {
    const tid = effectiveThread?.id || null;
    if (!tid) return;
    api.modifiedFilesList(tid).then((list) => {
      if (!Array.isArray(list) || !list.length) return;
      setChatThreads((prev) => prev.map((th) => {
        if (th.id !== tid) return th;
        const ctx = { ...(th.context || {}) };
        const existing = ctx.modifiedFiles || [];
        const byPath = new Map(existing.map((e) => [e.path, e]));
        for (const e of list) {
          const prevEntry = byPath.get(e.path);
          if (!prevEntry || (e.updated_at || 0) >= (prevEntry.updated_at || 0)) byPath.set(e.path, e);
        }
        ctx.modifiedFiles = Array.from(byPath.values()).sort((a, b) => (b.updated_at || 0) - (a.updated_at || 0)).slice(0, 50);
        return { ...th, context: ctx };
      }));
    }).catch(() => {});
  }, [effectiveThread?.id]);

  const [accordionOpen, setAccordionOpen] = useState({
    context: false,
    local: false,
    outputs: false
  });
  const [isRightSidebarOpen, setIsRightSidebarOpen] = useState(() => { try { return localStorage.getItem('arh.panel.open') !== '0'; } catch { return true; } });
  const [isMobileSidebarOpen, setIsMobileSidebarOpen] = useState(false);
  // UX refinements: collapsible nav + horizontally resizable right panel
  const [isSidebarCollapsed, setIsSidebarCollapsed] = useState(() => { try { return localStorage.getItem('arh.nav.collapsed') === '1'; } catch { return false; } });
  const [rightPanelWidth, setRightPanelWidth] = useState(() => { try { return Math.max(300, Number(localStorage.getItem('arh.panel.width')) || 380); } catch { return 380; } });
  React.useEffect(() => { try { localStorage.setItem('arh.nav.collapsed', isSidebarCollapsed ? '1' : '0'); } catch {} }, [isSidebarCollapsed]);
  React.useEffect(() => { try { localStorage.setItem('arh.panel.width', String(rightPanelWidth)); } catch {} }, [rightPanelWidth]);
  React.useEffect(() => { try { localStorage.setItem('arh.panel.open', isRightSidebarOpen ? '1' : '0'); } catch {} }, [isRightSidebarOpen]);
  const resizingRef = React.useRef(false);
  // The chat must stay usable: the panel never takes more than what leaves ~440px for the centre.
  const [winW, setWinW] = useState(() => window.innerWidth);
  React.useEffect(() => { const f = () => setWinW(window.innerWidth); window.addEventListener('resize', f); return () => window.removeEventListener('resize', f); }, []);
  const panelMax = Math.max(300, winW - (isSidebarCollapsed ? 56 : 224) - 8 - 420);
  const expandedPanelW = Math.max(panelMax, Math.min(Math.round(winW * 0.56), Math.max(360, winW - (isSidebarCollapsed ? 56 : 224) - 8 - 300)));
  const panelW = isRightPaneExpanded ? expandedPanelW : Math.min(rightPanelWidth, panelMax);
  const panelMaxRef = React.useRef(panelMax);
  panelMaxRef.current = panelMax;
  // Real backend data for the right panel / session context
  const [realJobs, setRealJobs] = useState([]);
  const [realArtifacts, setRealArtifacts] = useState([]);
  const [realMemStats, setRealMemStats] = useState(null);
  const [realUsage, setRealUsage] = useState([]);
  const [realTools, setRealTools] = useState([]);

  // Navigation Helper with History
  const navigateTo = (view, opts = {}) => {
    const nextThreadId = opts && 'threadId' in opts
      ? opts.threadId
      : (view === 'ai-chat' ? activeChatThreadId : null);
    const nextSpaceId = opts && 'spaceId' in opts
      ? opts.spaceId
      : (view === 'space' ? openSpaceId : null);
    const cur = viewHistory[historyIndex] || { view: activeView, threadId: activeChatThreadId, spaceId: openSpaceId };
    if (cur.view === view && cur.threadId === nextThreadId && cur.spaceId === nextSpaceId) {
      setIsMobileSidebarOpen(false);
      return;
    }
    const nextHistory = viewHistory.slice(0, historyIndex + 1);
    nextHistory.push({ view, threadId: nextThreadId, spaceId: nextSpaceId });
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
      } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        setIsSidebarCollapsed((v) => !v);
      } else if ((e.metaKey || e.ctrlKey) && e.key === '.') {
        e.preventDefault();
        setIsRightSidebarOpen((v) => !v);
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
    unsubs.push(on('chat://delta', ({ chat_id, text }) => patchLastAi(chat_id, (m) => ({
      ...m, realText: (m.realText || '') + text, streaming: true,
      thinking: m.thinking && !m.thinking.ms ? { ...m.thinking, ms: Date.now() - m.thinking.startedAt } : m.thinking,
    }))));
    // Read-only thinking: hidden working + harness steps (classify, drafts, calculator, checker)
    unsubs.push(on('chat://thinking', ({ chat_id, kind, text }) => patchLastAi(chat_id, (m) => {
      const th = m.thinking && m.thinking.startedAt ? m.thinking : { startedAt: Date.now(), steps: [], raw: '' };
      return { ...m, thinking: kind === 'step'
        ? { ...th, steps: [...(th.steps || []), { kind: 'progress', text }] }
        : { ...th, raw: (th.raw || '') + text } };
    })));
    unsubs.push(on('chat://done', ({ chat_id, model, usage }) => patchLastAi(chat_id, (m) => ({ ...m, streaming: false,
      thinking: m.thinking && !m.thinking.ms ? { ...m.thinking, ms: Date.now() - m.thinking.startedAt } : m.thinking, modelUsed: model, outputTokens: `${usage?.input_tokens ?? 0} in / ${usage?.output_tokens ?? 0} out tokens` }))));
    unsubs.push(on('chat://context', (c) => setChatThreads((prev) => prev.map((th) => {
      if (th.id !== c.chat_id) return th;
      const ctx = { ...(th.context || {}) };
      const add = (key, items, keyOf = (x) => x) => {
        const cur = ctx[key] || []; const seen = new Set(cur.map(keyOf));
        ctx[key] = [...cur, ...(items || []).filter((x) => !seen.has(keyOf(x)))].slice(-60);
      };
      if (c.kind === 'turn') {
        add('memoryUsed', c.memory_used, (m) => m.id);
        add('links', c.links);
        if (c.profile_used) ctx.profileUsed = true;
        ctx.turn = { effort: c.effort };
      } else if (c.kind === 'memory') {
        add('learned', c.learned, (m) => m.text);
        add('updated', c.updated, (m) => m.text);
      } else if (c.kind === 'reasoning') {
        ctx.turn = { ...(ctx.turn || {}), verified: c.verified, changed: c.changed, checks: c.checks };
      } else if (c.kind === 'skills') {
        add('skills', c.skills);
      } else if (c.kind === 'modified_file' && c.entry) {
        ctx.modifiedFiles = [c.entry, ...(ctx.modifiedFiles || []).filter((x) => x.path !== c.entry.path)].slice(0, 50);
      }
      return { ...th, context: ctx };
    }))));
    unsubs.push(on('files://changed', (payload) => {
      const files = Array.isArray(payload) ? payload : (Array.isArray(payload?.files) ? payload.files : []);
      const chatId = Array.isArray(payload) ? null : (payload?.chat_id || null);
      const jobId = Array.isArray(payload) ? null : (payload?.job_id || null);
      const entry = Array.isArray(payload) ? null : (payload?.entry || null);
      if (chatId) {
        setChatThreads((prev) => prev.map((th) => {
          if (th.id !== chatId) return th;
          const ctx = { ...(th.context || {}) };
          if (entry) ctx.modifiedFiles = [entry, ...(ctx.modifiedFiles || []).filter((x) => x.path !== entry.path)].slice(0, 50);
          else ctx.modifiedFiles = files;
          return { ...th, context: ctx };
        }));
        return;
      }
      if (jobId) {
        setChatThreads((prev) => prev.map((th) => {
          if (!(th.jobIds || []).includes(jobId)) return th;
          const ctx = { ...(th.context || {}) };
          if (entry) ctx.modifiedFiles = [entry, ...(ctx.modifiedFiles || []).filter((x) => x.path !== entry.path)].slice(0, 50);
          else ctx.modifiedFiles = files.filter((f) => f.job_id === jobId);
          return { ...th, context: ctx };
        }));
        return;
      }
      if (!Array.isArray(payload) && payload?.chat_id === null && files.length === 0) {
        setDraftModifiedFiles([]);
        setChatThreads((prev) => prev.map((th) => ({ ...th, context: { ...(th.context || {}), modifiedFiles: [] } })));
      }
    }));
    // Agent-task activity feeds the Context ledger of the chat that started the task.
    unsubs.push(on('osar://event', (e) => {
      if (e?.kind !== 'agent.step' || !e.job_id || !e.data?.tool) return;
      const tool = String(e.data.tool); const args = e.data.args || {};
      setChatThreads((prev) => prev.map((th) => {
        if (!(th.jobIds || []).includes(e.job_id)) return th;
        const ctx = { ...(th.context || {}) };
        const push = (key, v) => { if (v && !(ctx[key] || []).includes(v)) ctx[key] = [...(ctx[key] || []), v].slice(-60); };
        if (tool === 'web.fetch' || tool === 'web.search') push('sites', args.url || args.query);
        else if (tool.startsWith('mcp:')) push('connectors', tool.slice(4).split('/')[0]);
        else if (tool === 'design.ref') push('skills', 'OpenDesign: ' + String(args.path || '').split('/').slice(0, 2).join('/'));
        if (!tool.startsWith('mcp:')) push('skills', tool);
        return { ...th, context: ctx };
      }));
    }));
    unsubs.push(on('chat://error', ({ chat_id, error }) => patchLastAi(chat_id, (m) => ({ ...m, streaming: false, isError: true, realText: (m.realText || '') + `\n\n*Error: ${error}*` }))));
    // Harness actions the reply needs from the user (e.g. "this needs a Space").
    unsubs.push(on('chat://action', ({ chat_id, kind, intent }) => patchLastAi(chat_id, (m) => ({ ...m, action: { kind, intent } }))));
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

  // ---- Alerts: turn real runtime events into notifications ----
  const viewRef = React.useRef(activeView); viewRef.current = activeView;
  const threadRef = React.useRef(activeChatThreadId); threadRef.current = activeChatThreadId;
  const threadsRef = React.useRef(chatThreads); threadsRef.current = chatThreads;
  React.useEffect(() => {
    const unsubs = [];
    const looking = (chatId) => viewRef.current === 'ai-chat' && threadRef.current === chatId && !document.hidden;
    const threadOfJob = (jobId) => threadsRef.current.find((t) => (t.jobIds || []).includes(jobId));
    const jobTitle = (id) => api.jobView(id).then((v) => v?.job?.title || v?.job?.request || 'Agent task').catch(() => 'Agent task');
    const clip = (t, n = 140) => { const x = String(t || '').replace(/\s+/g, ' ').trim(); return x.length > n ? x.slice(0, n - 1) + '…' : x; };
    const addApproval = (a) => notify({
      key: 'appr-' + a.id, type: 'approval', badge: 'Needs your OK', requiresApproval: true, approvalId: a.id, jobId: a.job_id,
      title: `Agent wants to use ${a.tool}`, detail: clip(a.reason || JSON.stringify(a.args || {}), 160), threadId: threadOfJob(a.job_id)?.id,
    });
    api.approvals('pending').then((list) => (list || []).forEach(addApproval)).catch(() => {});
    unsubs.push(on('osar://event', async (e) => {
      if (!e?.job_id) return;
      const d = e.data || {};
      if (e.kind === 'approval.requested') {
        const list = await api.approvals('pending').catch(() => []);
        (list || []).filter((a) => a.job_id === e.job_id).forEach(addApproval);
      } else if (e.kind === 'job.waiting') {
        notify({ key: 'q-' + e.job_id + '-' + e.at, type: 'question', badge: 'Question for you', jobId: e.job_id, threadId: threadOfJob(e.job_id)?.id,
          title: await jobTitle(e.job_id), detail: clip(d.question || 'The agent needs an answer to continue.') });
      } else if (e.kind === 'job.done') {
        notify({ key: 'done-' + e.job_id, type: 'completed', badge: 'Task done', jobId: e.job_id, threadId: threadOfJob(e.job_id)?.id,
          title: await jobTitle(e.job_id), detail: clip(d.result || 'Finished. Open it to see the result.') });
      } else if (e.kind === 'job.failed') {
        notify({ key: 'fail-' + e.job_id, type: 'failed', badge: 'Task failed', jobId: e.job_id, threadId: threadOfJob(e.job_id)?.id,
          title: await jobTitle(e.job_id), detail: clip(d.error || 'The task stopped with an error.') });
      }
    }));
    unsubs.push(on('chat://done', ({ chat_id, text }) => {
      if (looking(chat_id)) return;
      const t = threadsRef.current.find((x) => x.id === chat_id);
      notify({ key: 'reply-' + chat_id + '-' + Date.now(), type: 'completed', badge: 'Reply ready', threadId: chat_id, title: t?.title || 'Chat', detail: clip(text) });
    }));
    unsubs.push(on('chat://error', ({ chat_id, error }) => {
      const t = threadsRef.current.find((x) => x.id === chat_id);
      notify({ key: 'cerr-' + chat_id + '-' + Date.now(), type: 'failed', badge: 'Reply failed', threadId: chat_id, title: t?.title || 'Chat', detail: clip(error) });
    }));
    unsubs.push(on('chat://context', (c) => {
      if (c.kind !== 'memory') return;
      for (const m of c.learned || []) notify({ key: 'mem-' + m.text, type: 'memory', badge: 'Learned', threadId: c.chat_id, title: 'Saved to memory', detail: clip(m.text), unread: false });
      for (const m of c.updated || []) notify({ key: 'memu-' + m.text, type: 'memory', badge: 'Memory updated', threadId: c.chat_id, title: 'Updated a memory', detail: clip(m.text + (m.was ? ` (was: ${m.was})` : '')), unread: false });
    }));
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
          if (v && v.files) for (const f of v.files) arts.push({ job: j.id, title: j.title || j.request, file: f, at: j.created_at });
        }
        setRealArtifacts(arts);
      }).catch(() => {});
    };
    load();
    const t = setInterval(load, 15000);
    let soon = null;
    const un = on('osar://job', () => { clearTimeout(soon); soon = setTimeout(load, 600); });
    return () => { clearInterval(t); clearTimeout(soon); un.then((f) => f()); };
  }, []);

  const seenOutputs = React.useRef(null);
  React.useEffect(() => {
    const keys = realArtifacts.map((a) => a.job + '/' + a.file);
    if (seenOutputs.current === null) { if (keys.length) seenOutputs.current = new Set(keys); return; }
    for (const a of realArtifacts) {
      const k = a.job + '/' + a.file;
      if (seenOutputs.current.has(k)) continue;
      seenOutputs.current.add(k);
      notify({ key: 'out-' + k, type: 'artifact', badge: 'New output', output: a, jobId: a.job, title: a.file.split('/').pop(), detail: a.title || '' });
    }
  }, [realArtifacts]);

  // Horizontal resize of the right panel via mouse drag
  React.useEffect(() => {
    const onMove = (e) => {
      if (!resizingRef.current) return;
      setRightPanelWidth(Math.min(panelMaxRef.current, Math.max(300, window.innerWidth - e.clientX)));
    };
    const onUp = () => { resizingRef.current = false; document.body.style.cursor = ''; document.body.style.userSelect = ''; };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
    return () => { window.removeEventListener('mousemove', onMove); window.removeEventListener('mouseup', onUp); };
  }, []);

  const applyHistoryEntry = (entry) => {
    if (!entry) return;
    if (typeof entry === 'string') {
      setActiveView(entry);
      return;
    }
    if (entry.view === 'ai-chat') {
      if (entry.threadId && chatThreads.some((t) => t.id === entry.threadId)) {
        setActiveChatThreadId(entry.threadId);
        setActiveView('ai-chat');
      } else {
        setActiveChatThreadId(null);
        resetDraftPanel();
        setActiveView('home');
      }
      return;
    }
    if (entry.view === 'space') {
      if (entry.spaceId && spacesList.some((s) => s.id === entry.spaceId)) {
        setOpenSpaceId(entry.spaceId);
        resetDraftPanel();
        setActiveView('space');
      } else {
        setOpenSpaceId(null);
        resetDraftPanel();
        setActiveView('home');
      }
      return;
    }
    if (entry.view === 'home') {
      setActiveChatThreadId(null);
    }
    setActiveView(entry.view);
  };

  const handleBack = () => {
    if (historyIndex > 0) {
      const prevIdx = historyIndex - 1;
      setHistoryIndex(prevIdx);
      applyHistoryEntry(viewHistory[prevIdx]);
    }
  };

  const handleForward = () => {
    if (historyIndex < viewHistory.length - 1) {
      const nextIdx = historyIndex + 1;
      setHistoryIndex(nextIdx);
      applyHistoryEntry(viewHistory[nextIdx]);
    }
  };

  const renderPlusMenu = (placement = 'bottom', overrides = {}) => (
    <ComposerPlusMenu
      placement={placement}
      onOpenChange={setComposerOverlayOpen}
      onUploadFiles={overrides.onUploadFiles || attachLocalFiles}
      onAddFolder={overrides.onAddFolder || (() => navigateTo('files'))}
      onRecordSkill={() => {
        setCustomPluginCategory('Skills');
        setIsAddPluginModalOpen(true);
        navigateTo('plugins');
      }}
      designSystem={designSystem}
      onSelectDesignSystem={setDesignSystem}
      plugins={marketplaceItems}
      pluginWarningCount={agentNotifications.filter((n) => n.requiresApproval && n.unread).length}
      onTogglePlugin={togglePluginInstall}
      onOpenPlugins={() => navigateTo('plugins')}
      researchEnabled={researchEnabled}
      onToggleResearch={() => setResearchEnabled((v) => !v)}
      memoryEnabled={memoryEnabled}
      onToggleMemory={() => setMemoryEnabled((v) => !v)}
    />
  );

  // ---- Agent mode: send the message as an agent job (plan -> work -> QA) with live progress, inline approvals and questions ----
  const [agentMode, setAgentMode] = useState(false);
  const [replyDrafts, setReplyDrafts] = useState({});
  React.useEffect(() => {
    const patchJob = (jobId, fn) => setChatThreads((prev) => prev.map((th) => {
      if (!(th.jobIds || []).includes(jobId)) return th;
      return { ...th, messages: th.messages.map((m) => (m.agentJob && m.agentJob.id === jobId ? { ...m, ...fn(m) } : m)) };
    }));
    const addStep = (m, text) => ({ agentJob: { ...m.agentJob, steps: [...(m.agentJob.steps || []), text].slice(-40) } });
    const un = on('osar://event', async (e) => {
      if (!e?.job_id) return;
      const id = e.job_id; const d = e.data || {};
      if (e.kind === 'job.planned') patchJob(id, (m) => ({ ...addStep(m, d.phases ? 'Plan: ' + d.phases.join(' → ') : 'Planned'), agentJob: { ...addStep(m, d.phases ? 'Plan: ' + d.phases.join(' → ') : 'Planned').agentJob, status: 'running' } }));
      else if (e.kind === 'phase.started') patchJob(id, (m) => addStep(m, 'Phase: ' + (d.name || '')));
      else if (e.kind === 'agent.step') patchJob(id, (m) => addStep(m, (d.thought || '') + (d.tool ? ` [${d.tool}]` : '')));
      else if (e.kind === 'qa.failed') patchJob(id, (m) => addStep(m, 'QA sent the work back for fixes'));
      else if (e.kind === 'approval.requested') {
        const list = await api.approvals('pending').catch(() => []);
        patchJob(id, (m) => ({ agentJob: { ...m.agentJob, status: 'waiting', approvals: (list || []).filter((a) => a.job_id === id) } }));
      } else if (e.kind === 'job.waiting') patchJob(id, (m) => ({ agentJob: { ...m.agentJob, status: 'waiting', question: d.question || 'The agent needs your answer.' } }));
      else if (e.kind === 'job.done' || e.kind === 'job.failed' || e.kind === 'job.cancelled') {
        const v = await api.jobView(id).catch(() => null);
        const result = v?.job?.result || d.error || '';
        const status = e.kind === 'job.done' ? 'done' : e.kind === 'job.failed' ? 'failed' : 'cancelled';
        patchJob(id, (m) => ({ streaming: false, isError: status === 'failed', realText: result || (status === 'cancelled' ? 'Cancelled.' : 'Done.'), agentJob: { ...m.agentJob, status, approvals: [], question: null, files: v?.files || [] } }));
      }
    });
    return () => { un.then((f) => f()); };
  }, []);
  const decideInline = async (jobId, a, approve) => {
    try { await api.decide(a.id, approve); } catch (err) { alert(String(err)); return; }
    setChatThreads((prev) => prev.map((th) => ({ ...th, messages: th.messages.map((m) => m.agentJob && m.agentJob.id === jobId
      ? { ...m, agentJob: { ...m.agentJob, status: 'running', approvals: (m.agentJob.approvals || []).filter((x) => x.id !== a.id) } } : m) })));
  };
  const answerInline = async (jobId) => {
    const text = (replyDrafts[jobId] || '').trim(); if (!text) return;
    try { await api.replyJob(jobId, text); } catch (err) { alert(String(err)); return; }
    setReplyDrafts((p) => ({ ...p, [jobId]: '' }));
    setChatThreads((prev) => prev.map((th) => ({ ...th, messages: th.messages.map((m) => m.agentJob && m.agentJob.id === jobId
      ? { ...m, agentJob: { ...m.agentJob, status: 'running', question: null } } : m) })));
  };
  const renderAgentJob = (msg) => {
    const j = msg.agentJob; if (!j) return null;
    const live = j.status === 'planning' || j.status === 'running' || j.status === 'waiting';
    return (
      <div className="rounded-xl border border-[#e6e7f0] bg-white p-3.5 space-y-2.5 shadow-2xs" data-agent-job={j.id || ''}>
        <div className="flex items-center gap-2 text-[11px] font-semibold tracking-wide text-slate-500">
          <span className="w-2 h-2 rounded-full" style={{ background: live ? 'var(--m-brand-grad)' : j.status === 'done' ? '#048a53' : '#d93838' }} />
          <span>Agent job</span>
          <span className={j.status === 'done' ? 'text-emerald-600' : j.status === 'failed' ? 'text-rose-600' : 'text-[#6d57ff]'}>{j.status}</span>
          {live && j.id && <button type="button" onClick={() => api.cancelJob(j.id).catch(() => {})} data-agent-cancel className="ml-auto text-[11px] font-medium px-2 py-0.5 rounded-md border border-[#e6e7f0] text-rose-600 hover:bg-rose-50 cursor-pointer">Cancel</button>}
        </div>
        {(j.steps || []).length > 0 && (
          <div className="space-y-1 max-h-40 overflow-y-auto">
            {j.steps.map((s, i) => (
              <div key={i} className="flex items-center gap-2 px-2.5 py-1 rounded-lg border border-[#e6e7f0] bg-[#f6f6fb] text-[11px] font-mono text-slate-600">
                <Check className="w-3 h-3 text-emerald-600 shrink-0" />
                <span className="break-words">{s}</span>
              </div>
            ))}
          </div>
        )}
        {(j.approvals || []).length > 1 && (
          <div className="flex items-center justify-between rounded-xl bg-white border border-[#e6e7f0] px-3 py-2 shadow-2xs">
            <span className="text-[11.5px] font-semibold text-slate-800">{j.approvals.length} staged actions waiting</span>
            <div className="flex gap-1.5">
              <button type="button" onClick={async () => {
                const ids = j.approvals.map((a) => a.id);
                try { await api.decideBatch(ids, true); } catch (e) { alert(String(e)); return; }
                setChatThreads((prev) => prev.map((th) => ({ ...th, messages: th.messages.map((m) => m.agentJob && m.agentJob.id === j.id ? { ...m, agentJob: { ...m.agentJob, status: 'running', approvals: [] } } : m) })));
              }} className="px-2.5 py-1 rounded-lg m-brand-btn text-[11px] font-semibold cursor-pointer">Approve All</button>
              <button type="button" onClick={async () => {
                const ids = j.approvals.map((a) => a.id);
                try { await api.decideBatch(ids, false); } catch (e) { alert(String(e)); return; }
                setChatThreads((prev) => prev.map((th) => ({ ...th, messages: th.messages.map((m) => m.agentJob && m.agentJob.id === j.id ? { ...m, agentJob: { ...m.agentJob, status: 'running', approvals: [] } } : m) })));
              }} className="px-2.5 py-1 rounded-lg bg-white border border-[#e6e7f0] text-slate-600 hover:text-rose-600 text-[11px] font-medium cursor-pointer">Deny All</button>
            </div>
          </div>
        )}
        {(j.approvals || []).map((a) => (
          <div key={a.id} className="rounded-xl border border-[#e6e7f0] bg-white p-3 space-y-2 shadow-2xs" data-approval={a.id}>
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-semibold text-slate-900">
                <span className="w-2 h-2 rounded-full bg-amber-500" />
                <span className="font-mono">{a.tool}</span>
                <span className="font-normal text-slate-500">({a.reason})</span>
              </div>
              <span className="text-[10px] font-medium px-2 py-0.5 rounded-full bg-amber-50 text-amber-700 border border-amber-200/70">Ask First</span>
            </div>
            <pre className="text-[11px] font-mono text-slate-700 bg-[#f6f6fb] border border-[#e6e7f0] rounded-lg px-2.5 py-1.5 whitespace-pre-wrap break-words max-h-24 overflow-y-auto">{JSON.stringify(a.args, null, 1)}</pre>
            <div className="flex justify-end gap-1.5">
              <button type="button" onClick={() => decideInline(j.id, a, false)} data-deny className="px-2.5 py-1 rounded-lg bg-white border border-[#e6e7f0] text-slate-600 hover:text-rose-600 text-xs font-medium cursor-pointer">Deny</button>
              <button type="button" onClick={() => decideInline(j.id, a, true)} data-approve className="px-3 py-1 rounded-lg m-brand-btn text-xs font-medium cursor-pointer">Allow once</button>
            </div>
          </div>
        ))}
        {j.question && (
          <div className="rounded-lg border border-indigo-200 bg-white p-2.5 space-y-1.5" data-agent-question>
            <p className="text-xs font-semibold text-slate-800">{j.question}</p>
            <div className="flex gap-1.5">
              <input value={replyDrafts[j.id] || ''} onChange={(e) => setReplyDrafts((p) => ({ ...p, [j.id]: e.target.value }))} onKeyDown={(e) => { if (e.key === 'Enter') answerInline(j.id); }} placeholder="Answer the agent…" className="flex-1 border border-indigo-100 rounded-lg px-2 py-1 text-xs outline-none focus:border-[#635BFF]" />
              <button type="button" onClick={() => answerInline(j.id)} className="px-3 py-1 rounded-lg bg-[#635BFF] text-white text-xs font-semibold cursor-pointer">Reply</button>
            </div>
          </div>
        )}
        {(j.files || []).length > 0 && (
          <div className="flex flex-wrap gap-1.5">{j.files.map((f) => <button key={f} type="button" onClick={() => openOutput({ job: j.id, file: f, title: f })} className="text-[11px] bg-indigo-50 text-[#635BFF] rounded-lg px-2 py-0.5 hover:bg-indigo-100 cursor-pointer">{f}</button>)}</div>
        )}
      </div>
    );
  };
  // One send path for Home, the chat view and the side panel. Creates a chat when none is open.
  const sendToChat = (text, threadId = activeChatThreadId, forceNew = false, spaceId = undefined, assistExtra = undefined) => {
    let query = String(text || '').trim();
    if (!query) return;
    const extras = [];
    if (researchEnabled) extras.push('[Mode: Deep Research]');
    if (designSystem) extras.push(`[Design system: ${designSystem}]`);
    if (!memoryEnabled) extras.push('[Memory: off for this turn]');
    let uploadedEntries = [...(assistExtra?.extraUploads || [])];
    const extraSkills = [...(assistExtra?.extraSkills || [])];
    if (attachedFiles.length) {
      uploadedEntries = [...uploadedEntries, ...attachedFiles.map((f) => ({ name: f.name, size: f.size }))];
      for (const f of attachedFiles) {
        extras.push(f.text ? `[File: ${f.name}]\n\`\`\`\n${f.text.slice(0, 8000)}\n\`\`\`` : `[Attached file: ${f.name}]`);
      }
      setAttachedFiles([]);
    }
    if (extras.length) query = `${extras.join('\n')}\n\n${query}`;
    const nowTime = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    const existing = !forceNew && chatThreads.find((t) => t.id === threadId);
    const id = existing ? existing.id : 'chat-' + Date.now().toString(36) + Math.floor(Math.random() * 1e4).toString(36);
    const userMsg = { id: 'u-' + Date.now(), sender: 'user', text: query, sentAt: nowTime };
    const aiReply = { id: 'a-' + (Date.now() + 1), sender: 'ai', sentAt: nowTime, modelUsed: '', outputTokens: '', realText: '', streaming: true };
    const history = (existing ? existing.messages : [])
      .filter((m) => !m.isError && (m.sender === 'user' || (m.sender === 'ai' && m.realText)))
      .map((m) => ({ role: m.sender === 'user' ? 'user' : 'assistant', content: m.sender === 'user' ? m.text : m.realText }));
    history.push({ role: 'user', content: query });
    const mergeContext = (baseCtx) => {
      const ctx = { ...(baseCtx || {}) };
      if (uploadedEntries.length) {
        const curUploads = ctx.uploads || [];
        const seen = new Set(curUploads.map((u) => (typeof u === 'string' ? u : (u?.path || u?.name))));
        ctx.uploads = [...curUploads, ...uploadedEntries.filter((u) => !seen.has(u.path || u.name))].slice(-60);
      }
      if (extraSkills.length) {
        ctx.skills = Array.from(new Set([...(ctx.skills || []), ...extraSkills])).slice(-40);
      }
      return ctx;
    };
    setChatThreads((prev) => existing
      ? prev.map((th) => (th.id !== id ? th : { ...th, updated: nowTime, context: mergeContext(th.context), messages: [...th.messages, userMsg, aiReply] }))
      : [{
          id,
          title: query.length > 48 ? query.slice(0, 47) + '…' : query,
          subtitle: 'Chat',
          updated: nowTime,
          messages: [userMsg, aiReply],
          context: mergeContext({}),
          panelState: { ...DEFAULT_PANEL_STATE },
          jobIds: [],
          spaceId: spaceId || null,
        }, ...prev]);
    if (!existing) resetDraftPanel();
    setActiveChatThreadId(id);
    const sid = existing ? existing.spaceId : spaceId;
    if (agentMode) {
      // run as an agent job; progress/approvals/questions render inline in the AI message
      setChatThreads((prev) => prev.map((th) => th.id !== id ? th : { ...th, messages: th.messages.map((m) => m.id === aiReply.id ? { ...m, streaming: true, realText: '', agentJob: { id: null, status: 'planning', steps: [], approvals: [], question: null, files: [] } } : m) }));
      api.submitJob(query, id).then((job) => {
        setChatThreads((prev) => prev.map((th) => th.id !== id ? th : { ...th, jobIds: [...(th.jobIds || []), job.id], messages: th.messages.map((m) => m.id === aiReply.id ? { ...m, agentJob: { ...m.agentJob, id: job.id } } : m) }));
      }).catch((err) => {
        setChatThreads((prev) => prev.map((th) => th.id !== id ? th : { ...th, messages: th.messages.map((m) => m.id === aiReply.id ? { ...m, streaming: false, isError: true, agentJob: null, realText: `*Error: ${err}*` } : m) }));
      });
      return id;
    }
    api.chatStream(id, history, modelChoice?.provider, modelChoice?.model, selectedEffort, sid || undefined).catch((err) => {
      setChatThreads((prev) => prev.map((th) => {
        if (th.id !== id) return th;
        const msgs = [...th.messages];
        const m = msgs[msgs.length - 1];
        if (m && m.sender === 'ai') msgs[msgs.length - 1] = { ...m, streaming: false, isError: true, realText: (m.realText || '') + `\n\n*Error: ${err}*` };
        return { ...th, messages: msgs };
      }));
    });
    return id;
  };

  const retryThreadError = (threadId, errMsgId, overrideChoice = undefined) => {
    const th = chatThreads.find((t) => t.id === threadId);
    if (!th) return;
    const idx = th.messages.findIndex((m) => m.id === errMsgId);
    const prior = idx >= 0 ? th.messages.slice(0, idx) : th.messages;
    const history = prior
      .filter((m) => !m.isError && (m.sender === 'user' || (m.sender === 'ai' && m.realText)))
      .map((m) => ({ role: m.sender === 'user' ? 'user' : 'assistant', content: m.sender === 'user' ? m.text : m.realText }));
    if (!history.length) return;
    const nowTime = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    const aiReply = { id: 'a-' + Date.now(), sender: 'ai', sentAt: nowTime, modelUsed: '', outputTokens: '', realText: '', streaming: true };
    if (overrideChoice !== undefined) setModelChoice(overrideChoice);
    const mc = overrideChoice !== undefined ? overrideChoice : modelChoice;
    setChatThreads((prev) => prev.map((t) => t.id === threadId ? { ...t, updated: nowTime, messages: [...prior, aiReply] } : t));
    api.chatStream(threadId, history, mc?.provider, mc?.model, selectedEffort, th.spaceId || undefined).catch((err) => {
      setChatThreads((prev) => prev.map((t) => t.id !== threadId ? t : {
        ...t,
        messages: t.messages.map((m) => m.id === aiReply.id ? { ...m, streaming: false, isError: true, realText: `\n\n*Error: ${err}*` } : m),
      }));
    });
  };

  // ---- Chat CRUD: rename, move to/out of a Space, delete ----
  const [chatMenu, setChatMenu] = useState(null);
  const renameChat = (id, title) => {
    const t = String(title || '').trim().slice(0, 120);
    if (t) setChatThreads((prev) => prev.map((th) => th.id === id ? { ...th, title: t } : th));
  };
  const pinChat = (id) => setChatThreads((prev) => prev.map((th) => th.id === id ? { ...th, pinned: !th.pinned } : th));
  const archiveChat = (id) => setChatThreads((prev) => prev.map((th) => th.id === id ? { ...th, archived: !th.archived } : th));
  const copyActiveChat = (mode = 'markdown') => {
    const th = effectiveThread || activeChatThread;
    if (!th) return;
    let text = '';
    if (mode === 'title') {
      text = th.title || 'New chat';
    } else if (mode === 'last-reply') {
      const lastAi = [...(th.messages || [])].reverse().find((m) => m.sender === 'ai' && (m.realText || m.text));
      text = lastAi ? (lastAi.realText || lastAi.text || '') : '';
    } else {
      text = (th.messages || [])
        .map((m) => `### ${m.sender === 'user' ? 'User' : 'Musaid'}\n\n${m.sender === 'user' ? (m.text || '') : (m.realText || m.text || '')}`)
        .join('\n\n---\n\n');
    }
    if (text) navigator.clipboard?.writeText(text).catch(() => {});
  };
  const setChatSpace = (id, spaceId) => setChatThreads((prev) => prev.map((th) => th.id === id ? { ...th, spaceId: spaceId || null } : th));
  const deleteChat = (id) => {
    setChatThreads((prev) => prev.filter((th) => th.id !== id));
    lastSavedRef.current.delete(id);
    api.chatRemove([id]).catch(() => {});
    if (activeChatThreadId === id) { setActiveChatThreadId(null); resetDraftPanel(); navigateTo('home', { threadId: null }); }
  };

  // Move a Home chat into a Space, then replay the request that needed it (e.g. task creation) there.
  const [pendingMove, setPendingMove] = useState(null);
  const moveChatToSpace = (threadId, guardMsgId, spaceId) => {
    const th = chatThreads.find((t) => t.id === threadId);
    if (!th || !spaceId) return;
    const idx = th.messages.findIndex((m) => m.id === guardMsgId);
    const prior = idx >= 0 ? th.messages.slice(0, idx) : th.messages;
    const history = prior
      .filter((m) => !m.isError && !m.action && (m.sender === 'user' || (m.sender === 'ai' && m.realText)))
      .map((m) => ({ role: m.sender === 'user' ? 'user' : 'assistant', content: m.sender === 'user' ? m.text : m.realText }));
    const spaceName = spacesList.find((s) => s.id === spaceId)?.name || 'the space';
    const nowTime = new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    const aiReply = { id: 'a-' + Date.now(), sender: 'ai', sentAt: nowTime, modelUsed: '', outputTokens: '', realText: '', streaming: true };
    setChatThreads((prev) => prev.map((t) => t.id !== threadId ? t : {
      ...t, spaceId, updated: nowTime,
      messages: [...t.messages.map((m) => m.id === guardMsgId ? { ...m, action: { ...m.action, done: true, spaceName } } : m), aiReply],
    }));
    if (!history.length) { setChatThreads((prev) => prev.map((t) => t.id !== threadId ? t : { ...t, messages: t.messages.filter((m) => m.id !== aiReply.id) })); return; }
    api.chatStream(threadId, history, modelChoice?.provider, modelChoice?.model, selectedEffort, spaceId).catch((err) => {
      setChatThreads((prev) => prev.map((t) => t.id !== threadId ? t : {
        ...t, messages: t.messages.map((m) => m.id === aiReply.id ? { ...m, streaming: false, isError: true, realText: `\n\n*Error: ${err}*` } : m),
      }));
    });
  };

  const sendWithAssist = async (rawText, assistData, threadId = activeChatThreadId, forceNew = false, spaceId = undefined) => {
    let body = String(rawText || '').trim();
    let slash = assistData?.activeSlash || null;
    if (!slash && body) {
      const parsed = parseLeadingSlash(body);
      if (parsed.cmd) {
        slash = parsed.cmd;
        body = parsed.rest;
      }
    }
    if (slash?.id === 'research') setResearchEnabled(true);
    if (!body && slash?.allowEmpty && slash.defaultPrompt) body = slash.defaultPrompt;
    if (!body && slash?.id === 'schedule') {
      assistData?.resetAssist?.();
      navigateTo('scheduled');
      return null;
    }
    const mentions = assistData?.mentions ? [...assistData.mentions] : [];
    if (!body && !mentions.length) return null;
    assistData?.resetAssist?.();
    const resolved = mentions.length
      ? await resolveMentionsPayload(mentions, chatThreads)
      : { blocks: [], uploadPaths: [], skillNames: [] };
    const prefixBlocks = [];
    if (slash && slash.id !== 'research') prefixBlocks.push(slash.instruction);
    if (resolved.blocks.length) prefixBlocks.push(...resolved.blocks);
    const finalQuery = prefixBlocks.length
      ? `${prefixBlocks.join('\n\n')}\n\n${body || 'Please review the attached context.'}`
      : body;
    return sendToChat(finalQuery, threadId, forceNew, spaceId, {
      extraUploads: resolved.uploadPaths.map((p) => ({ name: p.split(/[\\/]/).pop() || p, path: p })),
      extraSkills: resolved.skillNames,
    });
  };

  // Home prompt starts a fresh chat and opens it
  const handleHomeGenerate = async (customPrompt) => {
    const raw = customPrompt ?? promptInput;
    if (!String(raw || '').trim() && !homeAssist.activeSlash && !homeAssist.mentions.length) return;
    setPromptInput('');
    const tid = await sendWithAssist(raw, customPrompt ? null : homeAssist, null, true);
    if (tid) navigateTo('ai-chat', { threadId: tid });
  };

  const handleSendChat = async (e) => {
    e?.preventDefault();
    if (!chatInput.trim() && !chatAssist.activeSlash && !chatAssist.mentions.length) return;
    const raw = chatInput;
    setChatInput('');
    await sendWithAssist(raw, chatAssist);
  };

  const newChat = () => { setActiveChatThreadId(null); resetDraftPanel(); navigateTo('home', { threadId: null }); };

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

  // Ask an agent to produce a real artifact (runs as an agent job; the output appears here when it is written)
  const [artifactBusy, setArtifactBusy] = useState(false);
  const [artRename, setArtRename] = useState(null); // { key, value }
  const artKind = (f) => { const l = f.toLowerCase();
    if (l.endsWith('.echarts.json') || l.endsWith('.chart.json')) return 'Chart';
    if (l.endsWith('.slides.html')) return 'Slides';
    if (/\.html?$/.test(l)) return 'Design';
    if (/\.(md|txt)$/.test(l)) return 'Docs';
    if (/\.(csv|tsv)$/.test(l)) return 'Sheets';
    if (/\.(svg|png|jpg|jpeg|gif|webp)$/.test(l)) return 'Image';
    return 'Files'; };
  const handleCreateArtifact = async (e, presetCategory = null, presetTitle = null) => {
    e?.preventDefault?.();
    const ask = (presetTitle ?? artifactPrompt).trim();
    if (!ask) return;
    const kind = presetCategory ? `Create a ${presetCategory} artifact: ` : 'Create this artifact: ';
    setArtifactBusy(true);
    try {
      await api.submitJob(kind + ask, 'artifacts');
      notify({ key: 'art-start-' + Date.now(), type: 'scheduled', badge: 'Started', title: 'Creating artifact', detail: ask.slice(0, 120), unread: false });
      if (!presetTitle) setArtifactPrompt('');
    } catch (err) { alert('Could not start the agent: ' + err); }
    setArtifactBusy(false);
  };
  // Create a real schedule (rule syntax: "every N" minutes or "daily HH:MM +TZ")
  const [scheduleRule, setScheduleRule] = useState('daily 09:00');
  const handleCreateSchedule = async (customText, customRule) => {
    const text = (customText ?? schedulePrompt).trim();
    if (!text) return;
    let rule = (customRule ?? scheduleRule).trim() || 'daily 09:00';
    if (rule.startsWith('daily') && rule.split(/\s+/).length < 3) rule = `${rule} ${localTz()}`;
    try {
      await api.scheduleSave({ title: text.slice(0, 80), prompt: text, rule, enabled: true });
      if (!customText) setSchedulePrompt('');
      reloadSchedules();
    } catch (e) { alert('Could not save schedule: ' + e); }
  };

  const toggleScheduleStatus = async (job) => {
    await api.scheduleSave({ ...job, enabled: !job.enabled }).catch((e) => alert(String(e)));
    reloadSchedules();
  };
  const runScheduleNow = async (job) => { await api.scheduleRunNow(job.id).catch((e) => alert(String(e))); reloadSchedules(); };
  const deleteSchedule = async (job) => {
    if (!confirm(`Delete schedule "${job.title}"?`)) return;
    await api.scheduleDelete(job.id).catch(() => {});
    reloadSchedules();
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
    { id: 'tasks', label: 'Tasks', icon: ListChecks },
    { id: 'artifacts', label: 'Artifacts', icon: FileText },
    { id: 'scheduled', label: 'Scheduled', icon: Clock },
    { id: 'plugins', label: 'Plugins', icon: Puzzle },
  ];



  const currentSpace =
    personalSpaces.find((s) => s.id === activeSpaceId) || personalSpaces[0];
  const currentFolder =
    currentSpace?.folders.find((f) => f.id === activeFolderId) ||
    currentSpace?.folders[0];

  // Unified Model, Effort & Approval Pill Bar
  const renderModelEffortApprovalBar = (menuPrefix, placement = 'top') => {
    const efforts = ['Low', 'Medium', 'High', 'Max'];
    const approvals = ['Auto', 'Ask First', 'Manual'];
    const popPos = placement === 'bottom' ? 'top-full mt-1.5' : 'bottom-full mb-1.5';

    return (
      <div className="relative w-full flex flex-wrap items-center justify-center gap-1.5 mt-2.5 z-20">
        {/* 1. Model Selector Pill */}
        <div className="relative">
          <button
            type="button"
            onClick={() =>
              setOpenControlMenu(openControlMenu === `${menuPrefix}-model` ? null : `${menuPrefix}-model`)
            }
            className="flex items-center gap-1.5 bg-white/95 hover:bg-white border border-[#e6e7f0] shadow-2xs px-3 py-1 rounded-full text-[11.5px] font-medium text-slate-700 transition cursor-pointer"
          >
            <Sparkles className="w-3.5 h-3.5 text-[#6d57ff]" />
            <span className="max-w-[180px] truncate" title={modelChoice ? `${providerLabel(modelChoice.provider)} · ${modelChoice.model}` : 'Default provider and model'}>{selectedModel}</span>
            <ChevronDown className="w-3 h-3 text-slate-400" />
          </button>

          {openControlMenu === `${menuPrefix}-model` && (
            <ModelMenu
              choice={modelChoice}
              placement={placement}
              onPick={(c) => { setModelChoice(c); setOpenControlMenu(null); }}
              onClose={() => setOpenControlMenu(null)}
            />
          )}
        </div>

        {/* 2. Effort Selector Pill */}
        <div className="relative">
          <button
            type="button"
            onClick={() =>
              setOpenControlMenu(openControlMenu === `${menuPrefix}-effort` ? null : `${menuPrefix}-effort`)
            }
            className="flex items-center gap-1.5 bg-white/95 hover:bg-white border border-[#e6e7f0] shadow-2xs px-3 py-1 rounded-full text-[11.5px] font-medium text-slate-700 transition cursor-pointer"
          >
            <span>{selectedEffort}</span>
            <ChevronDown className="w-3 h-3 text-slate-400" />
          </button>

          {openControlMenu === `${menuPrefix}-effort` && (
            <div className={`absolute ${popPos} left-0 w-36 bg-white rounded-xl shadow-lg border border-[#e6e7f0] py-1 z-30`}>
              <div className="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-slate-400">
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
                  className={`w-full flex items-center justify-between px-3 py-1.5 text-xs text-left hover:bg-[#f6f6fb] transition ${
                    selectedEffort === eff ? 'font-semibold text-[#6d57ff] m-active-tint' : 'text-slate-700'
                  }`}
                >
                  <span>{eff}</span>
                  {selectedEffort === eff && <Check className="w-3 h-3 text-[#6d57ff]" />}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* 4. Agent Job Mode Toggle Pill */}
        <button
          type="button"
          data-agent-mode-toggle
          onClick={() => setAgentMode((v) => !v)}
          title="When on, sends prompts as multi-phase OSAR agent jobs (plan -> work -> QA) with inline approvals"
          className={`flex items-center gap-1.5 border shadow-2xs px-3 py-1 rounded-full text-[11.5px] font-medium transition cursor-pointer ${
            agentMode
              ? 'm-brand-btn border-transparent'
              : 'bg-white/95 hover:bg-white border-[#e6e7f0] text-slate-700'
          }`}
        >
          <Cpu className={`w-3.5 h-3.5 ${agentMode ? 'text-white' : 'text-[#6d57ff]'}`} />
          <span>{agentMode ? 'Agent Job' : 'Chat'}</span>
        </button>

        {/* 3. Approval Mode Pill */}
        <div className="relative">
          <button
            type="button"
            onClick={() =>
              setOpenControlMenu(openControlMenu === `${menuPrefix}-approval` ? null : `${menuPrefix}-approval`)
            }
            className="flex items-center gap-1.5 bg-white/95 hover:bg-white border border-[#e6e7f0] shadow-2xs px-3 py-1 rounded-full text-[11.5px] font-medium text-slate-700 transition cursor-pointer"
          >
            <Zap className={`w-3.5 h-3.5 ${approvalMode === 'Auto' ? 'text-[#6d57ff]' : 'text-amber-500'}`} />
            <span>{approvalMode}</span>
          </button>

          {openControlMenu === `${menuPrefix}-approval` && (
            <div className={`absolute ${popPos} right-0 w-40 bg-white rounded-xl shadow-lg border border-[#e6e7f0] py-1 z-30`}>
              <div className="px-3 py-1 text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                Action Approval
              </div>
              {approvals.map((app) => (
                <button
                  key={app}
                  type="button"
                  onClick={() => {
                    chooseApprovalMode(app);
                    setOpenControlMenu(null);
                  }}
                  className={`w-full flex items-center justify-between px-3 py-1.5 text-xs text-left hover:bg-[#f6f6fb] transition ${
                    approvalMode === app ? 'font-semibold text-[#6d57ff] m-active-tint' : 'text-slate-700'
                  }`}
                >
                  <span>{app}</span>
                  {approvalMode === app && <Check className="w-3 h-3 text-[#6d57ff]" />}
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
        ...spacesList
          .filter((x) => [x.name, x.description, x.goal].join(' ').toLowerCase().includes(q))
          .map((x) => ({ id: 'sp-' + x.id, title: x.name, category: 'Space', action: () => openSpace(x.id) })),
        ...chatThreads
          .filter((t) => (t.title || '').toLowerCase().includes(q) || (t.messages || []).some((m) => String(m.text || m.realText || '').toLowerCase().includes(q)))
          .slice(0, 12)
          .map((t) => ({ id: 'ch-' + t.id, title: t.title, category: 'Chat', action: () => { setActiveChatThreadId(t.id); navigateTo('ai-chat', { threadId: t.id }); } })),
        ...realArtifacts
          .filter((a) => (a.file + ' ' + (a.title || '')).toLowerCase().includes(q))
          .slice(0, 12)
          .map((a) => ({ id: 'out-' + a.job + a.file, title: a.file.split('/').pop(), category: 'Output', action: () => openOutput(a) })),
      ]
    : [];

  return (
    <div className="h-screen w-full bg-[#EEF0F8] text-slate-800 font-sans flex flex-col overflow-hidden select-none">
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

      {isNewSpaceOpen && (
        <SpaceForm onClose={() => { setIsNewSpaceOpen(false); setPendingMove(null); }} onDone={(id) => {
          setIsNewSpaceOpen(false);
          reloadSpaces();
          if (pendingMove) { moveChatToSpace(pendingMove.threadId, pendingMove.msgId, id); setPendingMove(null); }
          else openSpace(id);
        }} />
      )}

      {/* ==================== GLOBAL SEARCH MODAL (⌘K) ==================== */}
      {isSearchOpen && (
        <div
          onClick={() => setIsSearchOpen(false)}
          className="fixed inset-0 z-50 bg-slate-900/35 backdrop-blur-xs flex items-start justify-center pt-[18vh] px-4"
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
                placeholder="Search spaces, chats and outputs…"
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
                      { label: 'New space', view: '__newspace', icon: Plus },
                      { label: 'Tasks', view: 'tasks', icon: ListChecks },
                      { label: 'Artifacts', view: 'artifacts', icon: FileText },
                      { label: 'Scheduled', view: 'scheduled', icon: Clock },
                      { label: 'Plugins', view: 'plugins', icon: Puzzle },
                      { label: 'Settings', view: 'settings', icon: Settings },
                    ].map((quick) => {
                      const QIcon = quick.icon;
                      return (
                        <button
                          key={quick.label}
                          onClick={() => {
                            if (quick.view === '__newspace') setIsNewSpaceOpen(true); else navigateTo(quick.view);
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
                        if (item.action) item.action(); else navigateTo(item.view);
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
          className={`fixed lg:static inset-y-0 left-0 z-40 lg:z-10 ${isSidebarCollapsed ? 'w-14' : 'w-56'} bg-[#f6f6fb] border-r border-[#e6e7f0] flex flex-col justify-between p-3 overflow-y-auto shrink-0 transition-all duration-200 ${
            isMobileSidebarOpen ? 'translate-x-0' : '-translate-x-full lg:translate-x-0'
          }`}
        >
          <div>
            {/* Brand Header */}
            <div className="flex items-center justify-between px-2 py-2 mb-3">
              <button
                onClick={() => (isSidebarCollapsed ? setIsSidebarCollapsed(false) : newChat())}
                className="flex items-center gap-2.5 text-left group"
                aria-label={isSidebarCollapsed ? 'Expand navigation' : 'Home'}
                title={isSidebarCollapsed ? 'Expand navigation (Ctrl+B)' : 'Home'}
              >
                <WokSpaceLogo className="w-7 h-7 transition-transform group-hover:scale-105 shrink-0" />
                {!isSidebarCollapsed && (
                  <div>
                    <span className="font-semibold text-[14.5px] tracking-tight text-slate-900 block leading-none">
                      Musaid AI
                    </span>
                    <span className="text-[10px] font-medium text-slate-400">
                      Your Coworker
                    </span>
                  </div>
                )}
              </button>
              <button
                onClick={() => setIsSidebarCollapsed(!isSidebarCollapsed)}
                className={`p-1 text-slate-400 hover:text-[#6d57ff] rounded-md ${isSidebarCollapsed ? 'hidden' : ''}`}
                title="Collapse navigation (Ctrl+B)"
                aria-label="Collapse navigation"
              >
                <ChevronLeft className="w-4 h-4" />
              </button>
            </div>

            {/* Primary Navigation */}
            <nav className="space-y-0.5">
              {navItems.map((item) => {
                const Icon = item.icon;
                const isActive = item.id !== 'search' && item.id !== 'home' && activeView === item.id;
                return (
                  <button
                    key={item.id}
                    onClick={() => {
                      if (item.id === 'search') {
                        setIsSearchOpen(true);
                      } else if (item.id === 'home') {
                        newChat();
                      } else {
                        navigateTo(item.id);
                      }
                    }}
                    className={`w-full flex items-center justify-between px-3 py-2 rounded-xl text-[13px] font-medium transition-all ${
                      isActive
                        ? 'm-active-tint text-slate-900 border border-[#e6e7f0] font-semibold'
                        : 'text-slate-600 hover:bg-white/70 hover:text-slate-900'
                    }`}
                  >
                    <span className="flex items-center gap-2.5">
                      <Icon className={`w-4 h-4 ${isActive ? 'text-[#6d57ff]' : 'text-slate-500'}`} />
                      {!isSidebarCollapsed && <span>{item.label}</span>}
                    </span>
                    {!isSidebarCollapsed && item.shortcut && (
                      <span
                        className={`text-[10px] px-1.5 py-0.5 rounded border border-[#e6e7f0] ${
                          isActive
                            ? 'bg-white text-[#6d57ff]'
                            : 'text-slate-400 font-medium bg-white/60'
                        }`}
                      >
                        {item.shortcut}
                      </span>
                    )}
                  </button>
                );
              })}
            </nav>

            {/* Spaces Section */}
            <div className={`mt-4 pt-3 border-t border-indigo-100/70 ${isSidebarCollapsed ? 'hidden' : ''}`}>
              <div className="px-2.5 flex items-center justify-between text-[11px] font-semibold text-slate-400 mb-1.5">
                <span>Spaces</span>
                <button onClick={() => setIsNewSpaceOpen(true)} className="p-0.5 rounded text-slate-400 hover:text-[#635BFF]" title="New space" aria-label="New space">
                  <Plus className="w-3.5 h-3.5" />
                </button>
              </div>
              <div className="space-y-0.5 max-h-56 overflow-y-auto">
                {spacesList.length === 0 && (
                  <button onClick={() => setIsNewSpaceOpen(true)} className="w-full text-left px-2.5 py-1.5 text-[11px] text-slate-400 hover:text-[#635BFF]">+ Create your first space</button>
                )}
                {spacesList.map((sp) => {
                  const on = activeView === 'space' && openSpaceId === sp.id;
                  return (
                    <button key={sp.id} onClick={() => openSpace(sp.id)} title={sp.description || sp.name}
                      className={`w-full flex items-center gap-2 px-2.5 py-1.5 rounded-xl text-left transition ${on ? 'bg-indigo-50 text-[#635BFF] border border-indigo-200/70' : 'text-slate-700 hover:bg-indigo-50/50'}`}>
                      <SpaceIcon className={`w-3.5 h-3.5 shrink-0 ${on ? 'text-[#635BFF]' : 'text-slate-400'}`} />
                      <span className="flex-1 truncate text-xs font-semibold">{sp.name}</span>
                      {sp.items > 0 && <span className="text-[10px] text-slate-400">{sp.items}</span>}
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Recent Chats Section */}
            <div className={`mt-4 pt-3 border-t border-indigo-100/70 ${isSidebarCollapsed ? 'hidden' : ''}`}>
              <div className="px-2.5 flex items-center justify-between text-[11px] font-semibold text-slate-400 mb-1.5">
                <span>Recent Chats</span>
              </div>
              <div className="space-y-1 max-h-72 overflow-y-auto">
                {(() => {
                  const activeChats = chatThreads.filter((t) => !t.archived).sort((a, b) => (b.pinned ? 1 : 0) - (a.pinned ? 1 : 0));
                  const archivedChats = chatThreads.filter((t) => t.archived);
                  return (
                    <>
                      {activeChats.length === 0 && archivedChats.length === 0 && <p className="px-2.5 text-[11px] text-slate-400">No chats yet.</p>}
                      {activeChats.map((thread) => {
                        const isThreadActive = activeView === 'ai-chat' && activeChatThreadId === thread.id;
                        return (
                          <div key={thread.id} className="relative group" data-chat-row={thread.id}>
                            <button
                              type="button"
                              data-chat-menu={thread.id}
                              aria-label={`More for ${thread.title}`}
                              onClick={(e) => { e.stopPropagation(); setChatMenu(chatMenu === thread.id ? null : thread.id); }}
                              className="absolute right-1.5 top-1.5 z-10 p-1 rounded-md text-slate-400 opacity-0 group-hover:opacity-100 focus:opacity-100 hover:bg-white hover:text-[#635BFF] transition cursor-pointer"
                            >
                              <MoreHorizontal className="w-3.5 h-3.5" />
                            </button>
                            {chatMenu === thread.id && (
                              <>
                                <div className="fixed inset-0 z-20" onClick={() => setChatMenu(null)} />
                                <div className="absolute right-1 top-8 z-30 w-52 bg-white border border-indigo-100 rounded-xl shadow-lg p-1 text-xs">
                                  <button type="button" data-chat-action="rename" className="w-full text-left px-2.5 py-1.5 rounded-lg hover:bg-indigo-50 cursor-pointer"
                                    onClick={() => { const t = window.prompt('Rename chat', thread.title); setChatMenu(null); if (t != null) renameChat(thread.id, t); }}>Rename</button>
                                  <button type="button" data-chat-action="pin" className="w-full text-left px-2.5 py-1.5 rounded-lg hover:bg-indigo-50 cursor-pointer"
                                    onClick={() => { pinChat(thread.id); setChatMenu(null); }}>{thread.pinned ? 'Unpin' : 'Pin'}</button>
                                  <button type="button" data-chat-action="archive" className="w-full text-left px-2.5 py-1.5 rounded-lg hover:bg-indigo-50 cursor-pointer"
                                    onClick={() => { archiveChat(thread.id); setChatMenu(null); }}>{thread.archived ? 'Unarchive' : 'Archive'}</button>
                                  <p className="px-2.5 pt-1.5 pb-0.5 text-[10px] font-bold uppercase tracking-wide text-slate-400">Move to</p>
                                  {thread.spaceId && (
                                    <button type="button" data-chat-move="" className="w-full text-left px-2.5 py-1.5 rounded-lg hover:bg-indigo-50 cursor-pointer text-slate-600"
                                      onClick={() => { setChatSpace(thread.id, null); setChatMenu(null); }}>Home (no space)</button>
                                  )}
                                  {spacesList.filter((sp) => sp.id !== thread.spaceId).map((sp) => (
                                    <button key={sp.id} type="button" data-chat-move={sp.id} className="w-full text-left px-2.5 py-1.5 rounded-lg hover:bg-indigo-50 cursor-pointer truncate"
                                      onClick={() => { setChatSpace(thread.id, sp.id); setChatMenu(null); }}>{sp.name}</button>
                                  ))}
                                  <div className="my-1 border-t border-indigo-50" />
                                  <button type="button" data-chat-action="delete" className="w-full text-left px-2.5 py-1.5 rounded-lg hover:bg-rose-50 text-rose-600 cursor-pointer"
                                    onClick={() => { setChatMenu(null); if (window.confirm(`Delete the chat "${thread.title}"? This can't be undone.`)) deleteChat(thread.id); }}>Delete</button>
                                </div>
                              </>
                            )}
                            <button
                              onClick={() => {
                                setActiveChatThreadId(thread.id);
                                navigateTo('ai-chat', { threadId: thread.id });
                              }}
                              className={`w-full flex items-start gap-2 px-2.5 py-2 pr-8 rounded-xl text-left transition cursor-pointer ${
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
                                <div className="flex items-center gap-1 min-w-0">
                                  <p className="text-xs font-semibold truncate text-slate-800 flex-1">
                                    {thread.title}
                                  </p>
                                  {thread.pinned && (
                                    <span className="text-[9px] px-1 py-0.2 rounded bg-indigo-100/80 text-[#635BFF] font-semibold shrink-0" title="Pinned">Pin</span>
                                  )}
                                </div>
                                <p className="text-[10px] text-slate-400 truncate">
                                  {thread.spaceId && spacesList.find((s) => s.id === thread.spaceId) ? `${spacesList.find((s) => s.id === thread.spaceId).name} · ` : ''}{thread.updated}
                                </p>
                              </div>
                            </button>
                          </div>
                        );
                      })}
                      {archivedChats.length > 0 && (
                        <div className="pt-2 mt-1 border-t border-indigo-100/60">
                          <button
                            type="button"
                            onClick={() => setShowArchivedChats((v) => !v)}
                            className="w-full flex items-center justify-between px-2.5 py-1 text-[11px] font-semibold text-slate-400 hover:text-slate-600 cursor-pointer"
                          >
                            <span>Archived ({archivedChats.length})</span>
                            <span>{showArchivedChats ? '▾' : '▸'}</span>
                          </button>
                          {showArchivedChats && (
                            <div className="space-y-0.5 mt-1">
                              {archivedChats.map((thread) => (
                                <div key={thread.id} className="flex items-center gap-1 px-2 py-1 rounded-lg hover:bg-indigo-50/50 text-slate-500">
                                  <button
                                    type="button"
                                    onClick={() => { setActiveChatThreadId(thread.id); navigateTo('ai-chat', { threadId: thread.id }); }}
                                    className="flex-1 min-w-0 text-left text-[11px] truncate cursor-pointer"
                                  >
                                    {thread.title}
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => archiveChat(thread.id)}
                                    className="text-[10px] text-[#635BFF] hover:underline shrink-0 cursor-pointer"
                                  >
                                    Unarchive
                                  </button>
                                </div>
                              ))}
                            </div>
                          )}
                        </div>
                      )}
                    </>
                  );
                })()}
              </div>
            </div>
          </div>

          {/* Bottom Settings & User Profile */}
          <div className="pt-3 border-t border-[#e6e7f0] space-y-1.5">

            <button
              onClick={() => navigateTo('settings')}
              className={`w-full flex items-center gap-2.5 px-2.5 py-2 rounded-xl text-[13px] font-medium transition ${
                activeView === 'settings'
                  ? 'm-active-tint text-slate-900 border border-[#e6e7f0] font-semibold'
                  : 'text-slate-600 hover:bg-white/70 hover:text-slate-900'
              }`}
            >
              <Settings className={`w-4 h-4 ${activeView === 'settings' ? 'text-[#6d57ff]' : 'text-slate-500'}`} />
              {!isSidebarCollapsed && <span>Settings</span>}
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

        {/* ==================== WORKSPACE + RIGHT PANE COLUMN ==================== */}
        <div className="flex-1 flex flex-col min-w-0 min-h-0 bg-white">
          <div className="h-[2px] w-full shrink-0 opacity-85" style={{ background: 'var(--m-brand-grad)' }} />
          {/* Sleek Top Header Bar (Antigravity 2.0 UX) */}
          <header className="h-11 px-4 border-b border-[#e6e7f0] bg-white/95 flex items-center justify-between gap-3 shrink-0 z-20">
            <div className="flex items-center gap-1.5 min-w-0 text-[13px] text-slate-600">
              <div className="flex items-center gap-0.5 mr-1 shrink-0">
                <button
                  type="button"
                  onClick={handleBack}
                  disabled={historyIndex <= 0}
                  title="Navigate back"
                  aria-label="Navigate back"
                  className="w-7 h-7 rounded-full flex items-center justify-center text-slate-500 hover:bg-slate-100 hover:text-slate-900 disabled:opacity-30 disabled:hover:bg-transparent transition cursor-pointer"
                >
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" className="w-4 h-4" aria-hidden="true">
                    <path d="M19 12H5" />
                    <path d="m12 19-7-7 7-7" />
                  </svg>
                </button>
                <button
                  type="button"
                  onClick={handleForward}
                  disabled={historyIndex >= viewHistory.length - 1}
                  title="Navigate forward"
                  aria-label="Navigate forward"
                  className="w-7 h-7 rounded-full flex items-center justify-center text-slate-500 hover:bg-slate-100 hover:text-slate-900 disabled:opacity-30 disabled:hover:bg-transparent transition cursor-pointer"
                >
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" className="w-4 h-4" aria-hidden="true">
                    <path d="M5 12h14" />
                    <path d="m12 5 7 7-7 7" />
                  </svg>
                </button>
                <button
                  type="button"
                  onClick={() => setIsSearchOpen(true)}
                  title="Search (Ctrl+K)"
                  aria-label="Search workspace"
                  className="w-7 h-7 rounded-full flex items-center justify-center text-slate-500 hover:bg-slate-100 hover:text-slate-900 transition cursor-pointer"
                >
                  <Search className="w-[15px] h-[15px]" />
                </button>
              </div>
              {effectiveThread ? (
                <>
                  {effectiveThread.spaceId && spacesList.find((x) => x.id === effectiveThread.spaceId) && (
                    <>
                      <button type="button" onClick={() => openSpace(effectiveThread.spaceId)} className="font-medium text-slate-500 hover:text-slate-900 truncate max-w-[160px]">
                        {spacesList.find((x) => x.id === effectiveThread.spaceId).name}
                      </button>
                      <span className="text-slate-300">/</span>
                    </>
                  )}
                  <span className="font-medium text-slate-800 truncate">{effectiveThread.title || 'New chat'}</span>
                  {effectiveThread.pinned && <span className="text-[10px] px-1.5 py-0.2 rounded-full bg-slate-100 text-slate-500 shrink-0">Pinned</span>}
                </>
              ) : activeView === 'space' && openSpaceId ? (
                <span className="font-medium text-slate-800 truncate">{spacesList.find((x) => x.id === openSpaceId)?.name || 'Space'}</span>
              ) : (
                <span className="font-medium text-slate-500 capitalize">{activeView === 'home' ? 'Musaid AI' : activeView.replace(/-/g, ' ')}</span>
              )}
            </div>
            <TopRightControls
              thread={effectiveThread}
              jobs={realJobs}
              artifacts={realArtifacts}
              modifiedFiles={activeModifiedFiles}
              sideQuestions={activeSideQuestions}
              plugins={marketplaceItems}
              mcpServers={mcpServers}
              onTogglePlugin={togglePluginInstall}
              isRightSidebarOpen={isRightSidebarOpen}
              isRightPaneExpanded={isRightPaneExpanded}
              onToggleRightPane={() => setIsRightSidebarOpen((v) => !v)}
              onToggleExpandRightPane={() => setIsRightPaneExpanded((v) => !v)}
              onOpenPaneMode={openPaneMode}
              onOpenReviewFile={openReviewFile}
              onOpenArtifact={openOutput}
              onOpenBrowserUrl={openBrowserUrl}
              onOpenLocalFile={openLocalFile}
              onOpenFullPlugins={() => navigateTo('plugins')}
              onRenameChat={renameChat}
              onPinChat={pinChat}
              onArchiveChat={archiveChat}
              onCopyChat={copyActiveChat}
              unreadAlerts={unreadNotificationsCount}
              isAlertsOpen={isNotificationsOpen}
              onToggleAlerts={() => setIsNotificationsOpen((v) => !v)}
              onOverlayChange={setTopOverlayOpen}
            />
          </header>

          <div className="flex-1 flex min-w-0 min-h-0">
            {/* ==================== CENTER WORKSPACE PANE ==================== */}
            <main className="flex-1 flex flex-col min-w-0 bg-white overflow-y-auto">
          {/* VIEW: SPACE */}
          {activeView === 'space' && openSpaceId && (
            <SpaceView
              spaceId={openSpaceId}
              threads={chatThreads}
              library={realArtifacts}
              effortBar={renderModelEffortApprovalBar('space', 'top')}
              renderPlusMenu={(handlers) => renderPlusMenu('top', handlers)}
              spaces={spacesList}
              tools={realTools}
              owner={userProfile.name || 'Me'}
              onOverlayChange={setSpaceOverlayOpen}
              onEnableResearch={() => setResearchEnabled(true)}
              onStartChat={async (text, sid, assistData) => {
                const tid = await sendWithAssist(text, assistData, null, true, sid);
                if (tid) navigateTo('ai-chat', { threadId: tid });
              }}
              onOpenChat={(tid) => { setActiveChatThreadId(tid); navigateTo('ai-chat', { threadId: tid }); }}
              onRenameChat={renameChat}
              onPinChat={pinChat}
              onArchiveChat={archiveChat}
              onMoveChat={setChatSpace}
              onDeleteChat={deleteChat}
              onDeleted={() => { reloadSpaces(); navigateTo('home', { spaceId: null, threadId: null }); }}
            />
          )}

          {/* VIEW: SETTINGS */}
          {activeView === 'settings' && (
            <div className="flex-1 p-5 sm:p-6 overflow-y-auto" style={UNIFIED_CANVAS_BG}>
              <div className="flex flex-wrap items-center justify-between gap-3 mb-5">
                <div className="flex items-center gap-2.5">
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
              {settingsTab === 'providers' && <Providers />}

              {settingsTab === 'observability' && (() => {
                const rows = obsUsage || [];
                const totalIn = rows.reduce((s, r) => s + Number(r.input_tokens || 0), 0);
                const totalOut = rows.reduce((s, r) => s + Number(r.output_tokens || 0), 0);
                const totalTok = totalIn + totalOut;
                const totalCalls = rows.reduce((s, r) => s + Number(r.calls || 0), 0);
                const totalErrs = rows.reduce((s, r) => s + Number(r.errors || 0), 0);
                const totalCostAed = rows.reduce((s, r) => s + Number(r.cost_aed || 0), 0);
                const avgLatency = rows.length ? Math.round(rows.reduce((s, r) => s + Number(r.avg_ms || 0) * Number(r.calls || 1), 0) / Math.max(1, totalCalls)) : 0;
                const okPct = totalCalls ? (((totalCalls - totalErrs) / totalCalls) * 100).toFixed(1) : '100.0';
                const fmtTok = (n) => n >= 1e6 ? (n / 1e6).toFixed(2) + 'M' : n >= 1e3 ? (n / 1e3).toFixed(1) + 'K' : String(n);
                const maxTok = Math.max(1, ...rows.map((r) => Number(r.input_tokens || 0) + Number(r.output_tokens || 0)));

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
                      <button
                        onClick={reloadObs}
                        className="text-xs font-semibold px-3 py-1.5 rounded-xl bg-white/90 border border-indigo-100 text-[#635BFF] hover:bg-indigo-50 cursor-pointer transition"
                      >
                        Refresh telemetry
                      </button>
                    </div>

                    <div className="grid grid-cols-2 lg:grid-cols-4 gap-3.5">
                      {[
                        { label: `Tokens Used (${obsTimeframe})`, value: fmtTok(totalTok), sub: `In ${fmtTok(totalIn)} · Out ${fmtTok(totalOut)}` },
                        { label: `Spend (${obsTimeframe})`, value: `AED ${totalCostAed.toFixed(2)}`, sub: `${totalCalls} gateway call${totalCalls === 1 ? '' : 's'}` },
                        { label: 'Artifacts Generated', value: realArtifacts.length, sub: `${realJobs.length} total agent jobs` },
                        { label: 'Avg Latency', value: `${avgLatency} ms`, sub: `${okPct}% success (${totalErrs} errors)` },
                      ].map((kpi) => (
                        <div key={kpi.label} className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs">
                          <p className="text-[11px] font-medium text-slate-500 mb-1">{kpi.label}</p>
                          <p className="text-xl font-bold text-slate-900">{kpi.value}</p>
                          <p className="text-[10px] text-[#635BFF] font-medium mt-1">{kpi.sub}</p>
                        </div>
                      ))}
                    </div>

                    <div className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs space-y-3">
                      <h3 className="text-xs font-bold text-slate-900">Usage by Provider &amp; Gateway ({obsTimeframe})</h3>
                      {rows.length === 0 ? (
                        <p className="text-xs text-slate-400">No usage recorded in this timeframe yet.</p>
                      ) : (
                        rows.map((r, i) => {
                          const tok = Number(r.input_tokens || 0) + Number(r.output_tokens || 0);
                          const pct = Math.max(4, Math.round((tok / maxTok) * 100));
                          return (
                            <div key={(r.key || 'unknown') + '-' + (r.gateway || '') + '-' + i} className="space-y-1">
                              <div className="flex justify-between text-[11px]">
                                <span className="font-semibold text-slate-700">{r.key || '(default)'} <span className="text-slate-400 font-normal">· {r.gateway}</span></span>
                                <span className="text-slate-500 font-mono">{r.calls} calls · {fmtTok(tok)} tok · AED {Number(r.cost_aed || 0).toFixed(3)} · {r.avg_ms || 0}ms</span>
                              </div>
                              <div className="h-1.5 bg-indigo-50 rounded-full overflow-hidden">
                                <div className="h-full bg-gradient-to-r from-[#635BFF] to-[#7C69EF] rounded-full" style={{ width: `${pct}%` }} />
                              </div>
                            </div>
                          );
                        })
                      )}
                    </div>

                    <div className="bg-slate-900 text-slate-200 rounded-2xl p-4 border border-slate-800 shadow-sm">
                      <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
                        <div className="flex items-center gap-2">
                          <Terminal className="w-4 h-4 text-emerald-400" />
                          <h3 className="text-xs font-bold text-white">OpenTelemetry (OTel) Recent Spans</h3>
                        </div>
                        <span className="text-[10px] font-mono text-slate-400">{realTraces.length} spans stored locally in osar.db</span>
                      </div>
                      <div className="overflow-x-auto max-h-64 overflow-y-auto">
                        <table className="w-full text-left text-[11px] font-mono">
                          <thead>
                            <tr className="text-slate-400 border-b border-slate-800">
                              <th className="py-1.5 pr-3">Trace</th>
                              <th className="py-1.5 pr-3">Operation</th>
                              <th className="py-1.5 pr-3">Kind</th>
                              <th className="py-1.5 pr-3">Tokens</th>
                              <th className="py-1.5 pr-3">Duration</th>
                              <th className="py-1.5">Status</th>
                            </tr>
                          </thead>
                          <tbody className="divide-y divide-slate-800/80">
                            {realTraces.length === 0 ? (
                              <tr><td colSpan={6} className="py-4 text-center text-slate-500">No spans recorded yet.</td></tr>
                            ) : (
                              realTraces.slice(0, 30).map((sp) => {
                                const attrs = sp.attrs || {};
                                const inT = attrs['gen_ai.usage.input_tokens'];
                                const outT = attrs['gen_ai.usage.output_tokens'];
                                const tokLabel = inT != null || outT != null ? `${inT ?? 0}/${outT ?? 0}` : '—';
                                return (
                                  <tr key={sp.trace_id + '-' + sp.span_id} className="hover:bg-slate-800/40">
                                    <td className="py-1.5 pr-3 text-indigo-400">{String(sp.trace_id || '').slice(0, 10)}</td>
                                    <td className="py-1.5 pr-3 text-slate-200">{sp.name}</td>
                                    <td className="py-1.5 pr-3 text-amber-300">{sp.kind}</td>
                                    <td className="py-1.5 pr-3 text-slate-300">{tokLabel}</td>
                                    <td className="py-1.5 pr-3 text-slate-400">{sp.duration_ms ?? 0}ms</td>
                                    <td className="py-1.5">
                                      <span className={`px-1.5 py-0.5 rounded text-[10px] ${sp.status === 'error' ? 'bg-rose-500/20 text-rose-400' : 'bg-emerald-500/20 text-emerald-400'}`}>
                                        {sp.status || 'ok'}
                                      </span>
                                    </td>
                                  </tr>
                                );
                              })
                            )}
                          </tbody>
                        </table>
                      </div>
                    </div>

                    {realAudit && (
                      <div className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs">
                        <div className="flex items-center justify-between mb-3">
                          <h3 className="text-xs font-bold text-slate-900">Tamper-Evident Audit Log</h3>
                          <span className={`text-[11px] font-bold px-2.5 py-0.5 rounded-full ${realAudit.chain_ok ? 'bg-emerald-50 text-emerald-700' : 'bg-rose-50 text-rose-700'}`}>
                            Hash chain: {realAudit.chain_ok ? 'Intact' : 'BROKEN'} · {realAudit.entries} entries
                          </span>
                        </div>
                        <div className="overflow-x-auto max-h-56 overflow-y-auto">
                          <table className="w-full text-left text-[11px]">
                            <thead>
                              <tr className="text-slate-400 border-b border-indigo-100">
                                <th className="py-1.5 pr-3">When</th>
                                <th className="py-1.5 pr-3">Actor</th>
                                <th className="py-1.5 pr-3">Action</th>
                                <th className="py-1.5">Target</th>
                              </tr>
                            </thead>
                            <tbody className="divide-y divide-indigo-50">
                              {(realAudit.log || []).slice(0, 25).map((a, i) => (
                                <tr key={a.seq ?? i}>
                                  <td className="py-1.5 pr-3 text-slate-500 whitespace-nowrap">{a.at ? new Date(a.at).toLocaleString() : ''}</td>
                                  <td className="py-1.5 pr-3 font-mono text-slate-700">{a.actor}</td>
                                  <td className="py-1.5 pr-3 font-semibold text-[#635BFF]">{a.action}</td>
                                  <td className="py-1.5 text-slate-500 font-mono truncate max-w-xs">{a.target}</td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                        </div>
                      </div>
                    )}

                    {/* Phase 4: Training Trajectories & Neural Embedder */}
                    <div className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs space-y-3">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div>
                          <h3 className="text-xs font-bold text-slate-900">Training Trajectories &amp; Neural Embedder</h3>
                          <p className="text-[11px] text-slate-500">PII-redacted SFT &amp; DPO dataset capture + local/cloud neural embeddings</p>
                        </div>
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={async () => {
                              try {
                                const r = await api.memReembed(100);
                                setTrajExportMsg(`Re-embedded ${r.updated} memories (${r.stale} stale left).`);
                                reloadTrainingAndEmbedder();
                              } catch (e) { setTrajExportMsg(String(e)); }
                            }}
                            className="text-[11px] font-semibold px-3 py-1.5 rounded-xl border border-indigo-100 hover:bg-indigo-50 text-slate-700 cursor-pointer"
                          >
                            Re-embed Stale
                          </button>
                          <button
                            type="button"
                            onClick={async () => {
                              try {
                                const r = await api.trajectoryExport();
                                setTrajExportMsg(`Exported ${r.sft_count} SFT & ${r.dpo_count} DPO rows to ${r.dir}`);
                                reloadTrainingAndEmbedder();
                              } catch (e) { setTrajExportMsg(String(e)); }
                            }}
                            className="text-[11px] font-semibold px-3 py-1.5 rounded-xl bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white cursor-pointer"
                          >
                            Export SFT &amp; DPO JSONL
                          </button>
                        </div>
                      </div>
                      <div className="grid grid-cols-2 sm:grid-cols-4 gap-2.5 text-xs">
                        <div className="rounded-xl bg-[#FAF9FE] border border-indigo-100/70 p-2.5">
                          <div className="text-[10px] font-semibold text-slate-400 uppercase">Trajectories</div>
                          <div className="text-sm font-bold text-slate-900 mt-0.5">{trajStats?.total ?? 0}</div>
                        </div>
                        <div className="rounded-xl bg-[#FAF9FE] border border-indigo-100/70 p-2.5">
                          <div className="text-[10px] font-semibold text-slate-400 uppercase">DPO Pairs</div>
                          <div className="text-sm font-bold text-[#635BFF] mt-0.5">{trajStats?.dpo_pairs ?? 0}</div>
                        </div>
                        <div className="rounded-xl bg-[#FAF9FE] border border-indigo-100/70 p-2.5">
                          <div className="text-[10px] font-semibold text-slate-400 uppercase">Neural Embedder</div>
                          <div className="text-xs font-mono font-bold text-slate-900 mt-1 truncate">{embedderStatus?.model || 'hash-fallback'}</div>
                        </div>
                        <div className="rounded-xl bg-[#FAF9FE] border border-indigo-100/70 p-2.5">
                          <div className="text-[10px] font-semibold text-slate-400 uppercase">Stale Vectors</div>
                          <div className="text-sm font-bold text-slate-900 mt-0.5">{embedderStatus?.stale ?? 0}</div>
                        </div>
                      </div>
                      {trajExportMsg && <p className="text-[11px] font-mono text-emerald-700 bg-emerald-50 border border-emerald-100 rounded-xl px-3 py-1.5">{trajExportMsg}</p>}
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
                      onClick={async () => {
                        try {
                          await api.coreFileSave(activeCoreFile, coreFiles[activeCoreFile] || '');
                          setCoreSavedNotice(true);
                          setTimeout(() => setCoreSavedNotice(false), 1800);
                        } catch (e) {
                          alert('Could not save ' + activeCoreFile + ': ' + e);
                        }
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
              className="flex-1 flex flex-col justify-between p-4 sm:p-6 relative overflow-y-auto"
              style={UNIFIED_CANVAS_BG}
            >
              {/* Center Hero Prompt Box */}
              <div className="max-w-2xl w-full mx-auto my-auto py-6 flex flex-col items-center text-center z-10">
                <WokSpaceLogo className="w-12 h-12 mx-auto mb-3 drop-shadow-sm" />
                <h1 className="text-2xl sm:text-3xl font-semibold text-slate-900 tracking-tight">
                  {dynamicGreeting.headline}
                </h1>
                <p className="text-xs sm:text-sm text-slate-500 mt-1 mb-5">
                  {dynamicGreeting.subline}
                </p>

                {/* Mode Tabs Pill Bar */}
                <div className="inline-flex flex-wrap items-center justify-center gap-1 bg-white/90 backdrop-blur-md p-1 rounded-full border border-[#e6e7f0] shadow-2xs mb-3.5">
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
                        className={`flex items-center gap-1.5 px-3 py-1 rounded-full text-xs font-medium transition-all ${
                          active
                            ? 'm-active-tint text-[#6d57ff] border border-[#e6e7f0] font-semibold'
                            : 'text-slate-600 hover:bg-[#f6f6fb]'
                        }`}
                      >
                        <TabIcon className="w-3.5 h-3.5" />
                        <span>{tab.label}</span>
                      </button>
                    );
                  })}
                </div>

                {/* Main Prompt Input Card with Subtle 1px ClickUp × Dawn Gradient Ring */}
                <div className="relative z-30 w-full m-composer-ring text-left">
                  <div className="m-composer-inner p-4">
                    <ComposerPalette
                      trigger={homeAssist.trigger}
                      placement="bottom"
                      threads={chatThreads}
                      activeThreadId={activeChatThreadId}
                      spaces={spacesList}
                      tools={realTools}
                      onPickSlash={homeAssist.onPickSlash}
                      onPickMention={homeAssist.onPickMention}
                      onClose={() => homeAssist.setTrigger(null)}
                      selectedIndex={homeAssist.selectedIndex}
                      onCountChange={(c) => { homeAssist.countRef.current = c; }}
                      onSelectByIndexRef={homeAssist.selectByIndexRef}
                    />
                    <ComposerActiveChips
                      activeSlash={homeAssist.activeSlash}
                      onClearSlash={() => homeAssist.setActiveSlash(null)}
                      mentions={homeAssist.mentions}
                      onRemoveMention={(mid) => homeAssist.setMentions((prev) => prev.filter((m) => m.id !== mid))}
                      attachedFiles={attachedFiles}
                      onRemoveFile={(idx) => setAttachedFiles((prev) => prev.filter((_, i) => i !== idx))}
                      designSystem={designSystem}
                      onClearDesignSystem={() => setDesignSystem(null)}
                      researchEnabled={researchEnabled}
                      onClearResearch={() => setResearchEnabled(false)}
                    />
                    <textarea
                      ref={homeInputRef}
                      rows={2}
                      value={promptInput}
                      onChange={(e) => {
                        const v = e.target.value;
                        setPromptInput(v);
                        autoResizeTextarea(e.target, 240);
                        homeAssist.syncTrigger(v, e.target.selectionStart);
                      }}
                      onClick={(e) => homeAssist.syncTrigger(e.currentTarget.value, e.currentTarget.selectionStart)}
                      onKeyUp={(e) => {
                        if (!['ArrowUp', 'ArrowDown', 'Enter', 'Tab', 'Escape'].includes(e.key)) {
                          homeAssist.syncTrigger(e.currentTarget.value, e.currentTarget.selectionStart);
                        }
                      }}
                      onKeyDown={(e) => {
                        if (homeAssist.handleKeyDown(e)) return;
                        if (e.key === 'Enter' && !e.shiftKey) {
                          e.preventDefault();
                          handleHomeGenerate();
                        }
                      }}
                      placeholder={
                        homeAssist.activeSlash
                          ? `${homeAssist.activeSlash.cmd}: ${homeAssist.activeSlash.desc}`
                          : `Type your ${activePromptTab.toLowerCase()} request here... (/ for commands, @ to mention)`
                      }
                      className="w-full resize-none border-0 focus:outline-none text-sm text-slate-800 placeholder:text-slate-400 bg-transparent max-h-60 overflow-y-auto leading-relaxed"
                    />

                    <div className="flex items-center justify-between pt-2 mt-1 border-t border-[#e6e7f0]">
                      {renderPlusMenu('bottom')}

                      <div className="flex items-center gap-1.5">
                        <button
                          onClick={() =>
                            setPromptInput('Create a step-by-step plan to get a job in Dubai with ATS optimized resume.')
                          }
                          className="p-2 rounded-xl text-slate-400 hover:text-[#6d57ff] hover:bg-[#f6f6fb] transition"
                          title="Voice / Fill Sample"
                        >
                          <Mic className="w-4 h-4" />
                        </button>
                        <button
                          onClick={() => setActivePromptTab('Analyse')}
                          className="p-2 rounded-xl text-slate-400 hover:text-[#6d57ff] hover:bg-[#f6f6fb] transition"
                          title="Prompt Settings"
                        >
                          <SlidersHorizontal className="w-4 h-4" />
                        </button>
                        <button
                          onClick={() => handleHomeGenerate()}
                          disabled={!promptInput.trim() && !homeAssist.activeSlash && !homeAssist.mentions.length}
                          aria-label="Send"
                          title="Send (Enter)"
                          className="w-8 h-8 rounded-full m-brand-btn hover:opacity-95 disabled:opacity-40 flex items-center justify-center shadow-xs transition cursor-pointer"
                        >
                          <ArrowUp className="w-4 h-4" />
                        </button>
                      </div>
                    </div>
                  </div>
                </div>

                {/* Model, Effort & Approval Selector Pills below prompt */}
                {renderModelEffortApprovalBar('home', 'bottom')}

                {/* Recent 3 Artifacts + View All button below prompt */}
                <div className="w-full mt-7 text-left">
                  <div className="flex items-center justify-between mb-2.5 px-0.5">
                    <h2 className="text-xs font-semibold text-slate-800">Recent artifacts</h2>
                    <button
                      onClick={() => navigateTo('artifacts')}
                      className="flex items-center gap-1 text-xs font-medium text-[#6d57ff] hover:underline transition cursor-pointer"
                    >
                      <span>View all</span>
                      <ArrowRight className="w-3 h-3" />
                    </button>
                  </div>

                  {realArtifacts.length === 0 ? (
                    <p className="text-xs text-slate-400 px-1">Nothing yet. Ask for a chart, slides, a doc or a web page and it shows up here.</p>
                  ) : (
                    <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                      {[...realArtifacts].sort((a, b) => (b.at || 0) - (a.at || 0)).slice(0, 3).map((art) => (
                        <button
                          key={art.job + art.file}
                          onClick={() => openOutput(art)}
                          className="text-left bg-white/95 hover:bg-white rounded-xl p-2.5 border border-[#e6e7f0] shadow-2xs hover:shadow-sm transition cursor-pointer group"
                          title={art.title}
                        >
                          <Thumb item={art} className="h-16 mb-2" />
                          <div className="flex items-center justify-between gap-1 px-0.5">
                            <span className="text-[11.5px] font-medium text-slate-800 truncate group-hover:text-[#6d57ff]">{art.file.split('/').pop()}</span>
                            <span className="text-[10px] text-slate-400 shrink-0">{TYPE_LABEL[KIND(art.file)]}</span>
                          </div>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </div>
            </div>
          )}

          {/* VIEW: ARTIFACTS (real outputs written by agents) */}
          {activeView === 'artifacts' && (() => {
            const all = realArtifacts.map((a) => ({ ...a, key: a.job + '/' + a.file, name: a.file.split('/').pop(), category: artKind(a.file) }));
            const sq = artifactSearchQuery.trim().toLowerCase();
            const filtered = all
              .filter((a) => artifactCategoryFilter === 'All' || a.category === artifactCategoryFilter)
              .filter((a) => !sq || a.name.toLowerCase().includes(sq) || String(a.title || '').toLowerCase().includes(sq))
              .sort((a, b) => artifactSortBy === 'az' ? a.name.localeCompare(b.name) : artifactSortBy === 'za' ? b.name.localeCompare(a.name) : (b.at || 0) - (a.at || 0));
            const doRename = async (a) => {
              const nn = (artRename?.value || '').trim();
              setArtRename(null);
              if (!nn || nn === a.name) return;
              try { await api.artifactRename(a.job, a.file, nn); } catch (err) { alert(String(err)); }
            };
            const doDelete = async (a) => {
              if (!confirm(`Delete ${a.name}? This removes the file.`)) return;
              try { await api.artifactDelete(a.job, a.file); } catch (err) { alert(String(err)); }
            };
            const tiles = [['Docs', FileText], ['Slides', Presentation], ['Sheets', Table], ['Design', Palette], ['Data', BarChart3]];
            return (
              <div className="flex-1 flex flex-col justify-between p-5 sm:p-7 overflow-y-auto" style={UNIFIED_CANVAS_BG}>
                <div className="max-w-5xl w-full mx-auto">
                  <div className="flex flex-wrap items-center justify-between gap-3 mb-4">
                    <h1 className="text-xl font-bold text-slate-900 tracking-tight">Artifacts <span className="text-xs font-medium text-slate-400">· {all.length} output{all.length === 1 ? '' : 's'} from your agents</span></h1>
                    <div className="flex flex-wrap items-center gap-2">
                      <div className="relative">
                        <Search className="w-3.5 h-3.5 text-slate-400 absolute left-2.5 top-1/2 -translate-y-1/2" />
                        <input type="text" value={artifactSearchQuery} onChange={(e) => setArtifactSearchQuery(e.target.value)} placeholder="Search artifacts..." className="bg-white/90 border border-indigo-100/90 rounded-xl pl-8 pr-3 py-1.5 text-xs text-slate-700 placeholder:text-slate-400 focus:outline-none focus:ring-2 focus:ring-[#635BFF] w-44 sm:w-52 shadow-2xs" />
                      </div>
                      <select value={artifactCategoryFilter} onChange={(e) => setArtifactCategoryFilter(e.target.value)} className="bg-white/90 border border-indigo-100/90 rounded-xl px-2.5 py-1.5 text-xs text-slate-700 shadow-2xs">
                        {['All', 'Docs', 'Slides', 'Chart', 'Design', 'Sheets', 'Image', 'Files'].map((c) => <option key={c} value={c}>{c === 'All' ? 'All Types' : c}</option>)}
                      </select>
                      <select value={artifactSortBy} onChange={(e) => setArtifactSortBy(e.target.value)} className="bg-white/90 border border-indigo-100/90 rounded-xl px-2.5 py-1.5 text-xs text-slate-700 shadow-2xs">
                        <option value="recent">Recent</option><option value="az">Name (A–Z)</option><option value="za">Name (Z–A)</option>
                      </select>
                    </div>
                  </div>

                  <div className="mb-6">
                    <p className="text-xs font-semibold text-slate-600 mb-2.5">Make something new (an agent builds it)</p>
                    <div className="flex flex-wrap gap-2.5">
                      {tiles.map(([label, TIcon]) => (
                        <button key={label} disabled={artifactBusy || !artifactPrompt.trim()} onClick={() => handleCreateArtifact(null, label, artifactPrompt)} title={artifactPrompt.trim() ? `Create a ${label} from the prompt below` : 'Type what you want in the prompt below first'}
                          className="flex items-center gap-1.5 px-3 py-2 rounded-xl bg-white/90 border border-indigo-100 text-xs font-semibold text-slate-700 hover:border-[#635BFF] hover:text-[#635BFF] disabled:opacity-40 transition cursor-pointer">
                          <TIcon className="w-3.5 h-3.5" />{label}
                        </button>
                      ))}
                    </div>
                  </div>

                  {filtered.length === 0 ? (
                    <div className="bg-white/90 rounded-2xl border border-dashed border-indigo-200 py-12 text-center text-xs text-slate-400">
                      {all.length === 0 ? 'No artifacts yet. Describe one below and an agent will build it.' : 'No artifacts match your filter or search.'}
                    </div>
                  ) : (
                    <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4" data-artifacts-grid>
                      {filtered.map((a) => (
                        <div key={a.key} data-artifact={a.key} className="bg-white/95 rounded-2xl border border-indigo-100/80 hover:border-indigo-300 shadow-2xs hover:shadow-md transition overflow-hidden flex flex-col">
                          <button onClick={() => openOutput(a)} className="text-left p-4 cursor-pointer">
                            <span className="text-[10px] font-bold text-[#635BFF] bg-indigo-50 px-2 py-0.5 rounded-full">{a.category}</span>
                            {artRename?.key === a.key ? (
                              <input autoFocus value={artRename.value} onClick={(e) => e.stopPropagation()} onChange={(e) => setArtRename({ key: a.key, value: e.target.value })}
                                onKeyDown={(e) => { if (e.key === 'Enter') doRename(a); if (e.key === 'Escape') setArtRename(null); }} onBlur={() => doRename(a)}
                                className="mt-2 w-full border border-indigo-200 rounded-lg px-2 py-1 text-xs" />
                            ) : (
                              <h3 className="text-xs font-bold text-slate-900 mt-2 truncate">{a.name}</h3>
                            )}
                            <p className="text-[11px] text-slate-500 mt-0.5 line-clamp-2">{a.title}</p>
                            <p className="text-[10px] text-slate-400 mt-1">{a.at ? new Date(a.at).toLocaleString() : ''}</p>
                          </button>
                          <div className="flex gap-1.5 px-4 pb-3 mt-auto">
                            <button onClick={() => openOutput(a)} className="text-[11px] font-semibold px-2 py-1 rounded-lg border border-indigo-100 hover:bg-indigo-50 text-slate-600 cursor-pointer">Open</button>
                            <button onClick={() => setArtRename({ key: a.key, value: a.name })} data-artifact-rename={a.key} className="text-[11px] font-semibold px-2 py-1 rounded-lg border border-indigo-100 hover:bg-indigo-50 text-slate-600 cursor-pointer">Rename</button>
                            <button onClick={() => doDelete(a)} data-artifact-delete={a.key} className="text-[11px] font-semibold px-2 py-1 rounded-lg border border-rose-100 hover:bg-rose-50 text-rose-500 cursor-pointer">Delete</button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                <div className="max-w-3xl w-full mx-auto pt-6">
                  <form onSubmit={(e) => handleCreateArtifact(e)} className="bg-white rounded-2xl border border-indigo-100/90 shadow-md shadow-indigo-500/5 px-4 py-2.5 flex items-center gap-2">
                    <Sparkles className="w-4 h-4 text-[#635BFF] shrink-0" />
                    <input type="text" value={artifactPrompt} onChange={(e) => setArtifactPrompt(e.target.value)} placeholder="Describe an artifact to build (chart, slide deck, doc, prototype)..." className="flex-1 text-xs sm:text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none bg-transparent" />
                    <button type="submit" disabled={artifactBusy} className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 disabled:opacity-50 text-white text-xs font-semibold px-4 py-1.5 rounded-xl shadow-xs transition cursor-pointer shrink-0">Create</button>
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
                    <div>
                      <h1 className="text-lg font-bold text-slate-900">Scheduled Automations</h1>
                      <p className="text-xs text-slate-500">
                        Recurring workflows powered by Musaid AI coworker agents
                      </p>
                    </div>
                  </div>
                </div>

                {/* Proactive Inbox (2-Stage Safe Triage Queue) */}
                <div className="bg-white/95 rounded-2xl p-4 border border-indigo-200/80 shadow-xs space-y-3" data-proactive-inbox>
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <Sparkles className="w-4 h-4 text-[#635BFF]" />
                      <h2 className="text-xs font-bold text-slate-900">Proactive Inbox ({proactiveItems.length} pending)</h2>
                      {proactiveCfg && (
                        <span className="text-[10px] font-mono text-slate-400">
                          Quiet {proactiveCfg.quiet_start_hour}:00–{proactiveCfg.quiet_end_hour}:00 · cap {proactiveCfg.max_proposals_per_day}/day
                        </span>
                      )}
                    </div>
                    <div className="flex items-center gap-1.5">
                      {proactiveCfg && (
                        <button
                          onClick={async () => { const next = { ...proactiveCfg, enabled: !proactiveCfg.enabled }; await api.proactiveConfigSet(next).catch(() => {}); setProactiveCfg(next); }}
                          className={`text-[11px] font-semibold px-2.5 py-1 rounded-xl border cursor-pointer transition ${proactiveCfg.enabled ? 'border-emerald-200 bg-emerald-50 text-emerald-700' : 'border-slate-200 bg-slate-50 text-slate-500'}`}
                        >
                          {proactiveCfg.enabled ? 'Watcher On' : 'Watcher Paused'}
                        </button>
                      )}
                      <button
                        disabled={proactiveScanning}
                        onClick={async () => { setProactiveScanning(true); await api.proactiveScanNow().catch(() => {}); reloadProactive(); setProactiveScanning(false); }}
                        className="text-[11px] font-semibold px-2.5 py-1 rounded-xl border border-indigo-100 hover:bg-indigo-50 text-[#635BFF] cursor-pointer transition disabled:opacity-50"
                      >
                        {proactiveScanning ? 'Scanning…' : 'Scan Now'}
                      </button>
                    </div>
                  </div>
                  {proactiveItems.length === 0 ? (
                    <p className="text-[11px] text-slate-500">All clear — no overdue tasks or proactive suggestions waiting.</p>
                  ) : (
                    <div className="space-y-2">
                      {proactiveItems.map((p) => (
                        <div key={p.id} data-proactive-id={p.id} className="rounded-xl border border-indigo-100 bg-[#FAF9FE] p-3 flex flex-wrap items-center justify-between gap-3">
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-1.5">
                              <span className={`text-[9px] font-bold uppercase px-1.5 py-0.5 rounded-full ${p.priority === 'high' ? 'bg-rose-100 text-rose-700' : 'bg-indigo-100 text-[#635BFF]'}`}>{p.priority}</span>
                              <span className="text-[10px] font-mono text-slate-400">{p.pack}</span>
                            </div>
                            <p className="text-xs font-bold text-slate-900 mt-0.5">{p.title}</p>
                            <p className="text-[11px] text-slate-600 mt-0.5">{p.summary}</p>
                          </div>
                          <div className="flex items-center gap-1.5 shrink-0">
                            <button onClick={async () => { await api.proactiveApprove(p.id).catch((e) => alert(String(e))); reloadProactive(); }} className="px-2.5 py-1 rounded-lg bg-[#635BFF] text-white text-[11px] font-semibold cursor-pointer">Approve &amp; Run</button>
                            <button onClick={async () => { await api.proactiveDismiss(p.id).catch(() => {}); reloadProactive(); }} className="px-2.5 py-1 rounded-lg bg-white border border-slate-200 text-slate-600 text-[11px] font-semibold cursor-pointer">Dismiss</button>
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* Active Scheduled Jobs List (real, backed by the scheduler) */}
                <div className="space-y-2.5" data-schedule-list>
                  {scheduledJobs.length === 0 && (
                    <p className="text-xs text-slate-500 bg-white/80 border border-indigo-100/80 rounded-2xl p-4">No schedules yet. Pick a template below or describe a recurring task.</p>
                  )}
                  {scheduledJobs.map((job) => (
                    <div
                      key={job.id}
                      data-schedule-id={job.id}
                      className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs flex flex-wrap items-center justify-between gap-3"
                    >
                      <div className="flex items-start gap-3 min-w-0">
                        <div className="w-9 h-9 rounded-xl bg-indigo-50 text-[#635BFF] border border-indigo-100 flex items-center justify-center shrink-0">
                          <Clock className="w-4 h-4" />
                        </div>
                        <div className="min-w-0">
                          <h3 className="text-xs font-bold text-slate-900 truncate">{job.title}</h3>
                          <p className="text-[11px] text-slate-500 mt-0.5">
                            {ruleLabel(job.rule)} · Next: {fmtWhen(job.next_run)} · Last: {job.last_run ? fmtWhen(job.last_run) : 'never'}{job.last_status ? ` (${job.last_status})` : ''} · {job.runs} run{job.runs === 1 ? '' : 's'}
                          </p>
                        </div>
                      </div>
                      <div className="flex items-center gap-2">
                        <span
                          className={`text-[10px] font-bold px-2.5 py-0.5 rounded-full ${
                            job.enabled
                              ? 'bg-emerald-50 text-emerald-700 border border-emerald-200/80'
                              : 'bg-slate-100 text-slate-500'
                          }`}
                        >
                          {job.enabled ? 'Active' : 'Paused'}
                        </span>
                        <button onClick={() => runScheduleNow(job)} data-schedule-run={job.id} className="text-[11px] font-semibold px-2.5 py-1 rounded-xl border border-indigo-100 hover:bg-indigo-50 text-slate-600 hover:text-[#635BFF] cursor-pointer transition" title="Run now">Run now</button>
                        <button
                          onClick={() => toggleScheduleStatus(job)}
                          data-schedule-toggle={job.id}
                          className="p-1.5 rounded-xl border border-indigo-100 hover:bg-indigo-50 text-slate-600 hover:text-[#635BFF] cursor-pointer transition"
                          title={job.enabled ? 'Pause Schedule' : 'Resume Schedule'}
                        >
                          {job.enabled ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5" />}
                        </button>
                        <button onClick={() => deleteSchedule(job)} data-schedule-delete={job.id} className="p-1.5 rounded-xl border border-rose-100 hover:bg-rose-50 text-rose-500 cursor-pointer transition" title="Delete schedule"><X className="w-3.5 h-3.5" /></button>
                      </div>
                    </div>
                  ))}
                </div>

                {/* Schedule Templates (valid scheduler rules) */}
                <div>
                  <p className="text-xs font-bold text-slate-700 mb-2.5">Quick Schedule Templates</p>
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                    {[
                      { title: 'Daily brief: summarize my open tasks and priorities', cadence: 'Daily · 8:00 AM', rule: 'daily 08:00' },
                      { title: 'Hourly check: look for new items that need my attention', cadence: 'Every 60 min', rule: 'every 60' },
                      { title: 'Evening wrap-up: what got done today and what is next', cadence: 'Daily · 6:00 PM', rule: 'daily 18:00' },
                    ].map((tpl) => (
                      <button
                        key={tpl.title}
                        onClick={() => handleCreateSchedule(tpl.title, tpl.rule)}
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
                  <select value={scheduleRule} onChange={(e) => setScheduleRule(e.target.value)} className="text-[11px] border border-indigo-100 rounded-lg px-1.5 py-1 bg-white text-slate-600">
                    <option value="every 15">Every 15 min</option>
                    <option value="every 60">Hourly</option>
                    <option value="daily 07:30">Daily 7:30</option>
                    <option value="daily 09:00">Daily 9:00</option>
                    <option value="daily 18:00">Daily 18:00</option>
                  </select>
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

          {/* VIEW: MCP 2.0 SERVERS, CONNECTORS & NEURAL TOOL DISCOVERY */}
          {activeView === 'plugins' && (() => {
            const doImport = async () => {
              setMcpBusy(true);
              try {
                const res = await api.mcpImportExternal();
                reloadMcp();
                alert(res.imported?.length
                  ? `Imported ${res.imported.length} MCP server(s) from ${(res.sources || []).join(', ')} (disabled by default — toggle on to connect): ${res.imported.join(', ')}`
                  : 'No new MCP servers found in Claude Desktop, Claude Code, or Cursor configs.');
              } catch (e) { alert('Import failed: ' + e); }
              setMcpBusy(false);
            };
            const doSave = async (e) => {
              e.preventDefault();
              if (!mcpForm.name.trim()) return;
              setMcpBusy(true);
              try {
                const cfg = mcpForm.transport === 'http'
                  ? { type: 'http', url: mcpForm.url.trim(), enabled: true }
                  : { type: 'stdio', command: mcpForm.command.trim(), args: mcpForm.args.trim() ? mcpForm.args.trim().split(/\s+/) : [], enabled: true };
                await api.mcpSaveServer(mcpForm.name.trim(), cfg);
                setMcpForm({ name: '', transport: 'http', url: '', command: '', args: '', clientId: '', scope: '' });
                setIsAddPluginModalOpen(false);
                reloadMcp();
              } catch (err) { alert('Could not save MCP server: ' + err); }
              setMcpBusy(false);
            };
            const doDiscover = async (e) => {
              e.preventDefault();
              if (!mcpDiscoverQ.trim()) { setMcpDiscoverRes(null); return; }
              const res = await api.mcpDiscover(mcpDiscoverQ.trim(), 12).catch(() => null);
              setMcpDiscoverRes(res);
            };
            return (
              <div className="flex-1 p-5 sm:p-7 overflow-y-auto" style={UNIFIED_CANVAS_BG}>
                <div className="max-w-5xl w-full mx-auto space-y-5">
                  {/* Antigravity-style Plugins Manager Header */}
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                      <h1 className="text-xl font-bold text-slate-900 tracking-tight">Plugins</h1>
                      <p className="text-xs text-slate-500 mt-0.5">
                        Plugins combine connectors with preset skills and tools · {realTools.length} active tools in gateway
                      </p>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                      <button onClick={() => setShowMcpDrawer(true)} className="px-3 py-1.5 rounded-xl bg-white/90 border border-[#e6e7f0] hover:border-[#6d57ff] text-xs font-medium text-slate-600 cursor-pointer transition">
                        MCP Gateway ({mcpServers.length})
                      </button>
                    </div>
                  </div>

                  {/* 3 Clean Tabs: Plugins | Connectors | Skills */}
                  <div className="inline-flex items-center gap-0.5 bg-[#f6f6fb] border border-[#e6e7f0] p-0.5 rounded-xl">
                    {[
                      { id: 'plugins', label: 'Plugins' },
                      { id: 'connectors', label: 'Connectors' },
                      { id: 'skills', label: `Skills (${realTools.length})` },
                    ].map((tab) => (
                      <button
                        key={tab.id}
                        type="button"
                        onClick={() => setPluginsTab(tab.id)}
                        className={`px-3.5 py-1.5 rounded-lg text-xs font-semibold transition cursor-pointer ${
                          pluginsTab === tab.id
                            ? 'bg-white text-[#6d57ff] shadow-2xs border border-[#e6e7f0]'
                            : 'text-slate-600 hover:text-slate-900'
                        }`}
                      >
                        {tab.label}
                      </button>
                    ))}
                  </div>

                  {/* TAB 1: PLUGINS (Connectors + Preset Skills + Tools bundles) */}
                  {pluginsTab === 'plugins' && (
                    <PluginsBundlesView onMcpUpdated={reloadMcp} />
                  )}

                  {/* TAB 2: CONNECTORS (Individual app connectors via OAuth) */}
                  {pluginsTab === 'connectors' && (
                    <ConnectorsCatalogView onMcpUpdated={reloadMcp} />
                  )}

                  {/* TAB 3: SKILLS (Semantic Discovery + Active Tools in Gateway) */}
                  {pluginsTab === 'skills' && (
                    <div className="space-y-5">
                      <form onSubmit={doDiscover} className="bg-white/95 rounded-2xl border border-[#e6e7f0] p-3 flex items-center gap-2 shadow-2xs">
                        <Search className="w-4 h-4 text-[#6d57ff] shrink-0" />
                        <input value={mcpDiscoverQ} onChange={(e) => setMcpDiscoverQ(e.target.value)} placeholder="Search skills & tools semantically (e.g., 'create task', 'send slack message', 'search memory')..." className="flex-1 text-xs sm:text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none bg-transparent" />
                        <button type="submit" className="px-3 py-1.5 rounded-xl bg-indigo-50 text-[#6d57ff] text-xs font-semibold hover:bg-indigo-100 cursor-pointer">Discover</button>
                      </form>

                      {mcpDiscoverRes && (
                        <div className="bg-white/95 rounded-2xl border border-indigo-200 p-4 space-y-2.5 shadow-xs">
                          <div className="flex items-center justify-between">
                            <span className="text-xs font-bold text-[#6d57ff]">Discovery Results ({(mcpDiscoverRes.tools || []).length} tools · {(mcpDiscoverRes.skills || []).length} skills)</span>
                            <button onClick={() => setMcpDiscoverRes(null)} className="text-slate-400 hover:text-slate-600 cursor-pointer"><X className="w-4 h-4" /></button>
                          </div>
                          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                            {(mcpDiscoverRes.tools || []).map((t) => (
                              <div key={t.name} className="rounded-xl border border-[#e6e7f0] bg-[#FAF9FE] p-2.5">
                                <div className="flex items-center justify-between gap-2">
                                  <span className="font-mono text-xs font-bold text-slate-900">{t.name}</span>
                                  <span className="text-[10px] font-semibold uppercase px-1.5 py-0.5 rounded bg-indigo-100 text-[#6d57ff]">{t.risk}</span>
                                </div>
                                <p className="text-[11px] text-slate-600 mt-1 line-clamp-2">{t.description}</p>
                              </div>
                            ))}
                          </div>
                        </div>
                      )}

                      {/* Active Tools in Gateway */}
                      <div className="space-y-2.5">
                        <div className="flex items-center justify-between px-0.5">
                          <h2 className="text-sm font-semibold text-slate-900 tracking-tight">Active Tools in Gateway ({realTools.length})</h2>
                        </div>
                        {realTools.length === 0 ? (
                          <div className="bg-white/90 rounded-2xl border border-dashed border-[#d7d9e6] py-10 text-center text-xs text-slate-500">
                            No active tools registered in the gateway yet.
                          </div>
                        ) : (
                          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
                            {realTools.map((t) => (
                              <div key={t.name} className="bg-white/95 rounded-2xl border border-[#e6e7f0] p-3.5 shadow-2xs space-y-1.5">
                                <div className="flex items-center justify-between gap-2">
                                  <span className="font-mono text-xs font-semibold text-slate-900 truncate">{t.name}</span>
                                  {t.risk && (
                                    <span className="text-[10px] font-semibold uppercase px-1.5 py-0.5 rounded-full bg-[#f6f6fb] border border-[#e6e7f0] text-slate-500 shrink-0">
                                      {t.risk}
                                    </span>
                                  )}
                                </div>
                                <p className="text-[11px] text-slate-500 line-clamp-2 leading-relaxed">{t.description || 'Gateway tool'}</p>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    </div>
                  )}

                  {/* Slide-over Backend MCP Gateway Drawer */}
                  {showMcpDrawer && (
                  <div onClick={() => setShowMcpDrawer(false)} className="fixed inset-0 z-50 bg-slate-900/25 backdrop-blur-[1px] flex justify-end">
                    <div onClick={(e) => e.stopPropagation()} className="w-full max-w-2xl h-full bg-[#f8f8fb] border-l border-[#e6e7f0] shadow-2xl flex flex-col">
                      <div className="px-5 py-3.5 bg-white border-b border-[#e6e7f0] flex items-center justify-between">
                        <div>
                          <h2 className="text-sm font-semibold text-slate-900">MCP Gateway &amp; Backend Engine</h2>
                          <p className="text-[11px] text-slate-500">Manage underlying MCP 2.0 servers powering Plugins, Connectors, and Skills.</p>
                        </div>
                        <button onClick={() => setShowMcpDrawer(false)} className="text-slate-400 hover:text-slate-700 cursor-pointer"><X className="w-4 h-4" /></button>
                      </div>
                      <div className="flex-1 overflow-y-auto p-5 space-y-4">
                        <div className="flex flex-wrap items-center gap-2">
                          <button onClick={doImport} disabled={mcpBusy} className="px-3 py-1.5 rounded-xl bg-white border border-[#e6e7f0] hover:border-[#6d57ff] text-xs font-semibold text-slate-700 cursor-pointer transition">
                            Import mcp.json
                          </button>
                          <button onClick={() => { setMcpBusy(true); api.mcpReconnect().finally(() => { reloadMcp(); setMcpBusy(false); }); }} disabled={mcpBusy} className="px-3 py-1.5 rounded-xl bg-white border border-[#e6e7f0] hover:border-[#6d57ff] text-xs font-semibold text-slate-700 cursor-pointer transition">
                            Reconnect All
                          </button>
                          <button onClick={() => setIsAddPluginModalOpen(true)} className="flex items-center gap-1.5 m-brand-btn text-xs font-semibold px-3.5 py-1.5 rounded-xl shadow-xs cursor-pointer transition">
                            <Plus className="w-3.5 h-3.5" /> Add MCP Server
                          </button>
                        </div>
                        <LocalEngineAdvancedCard onMcpUpdated={reloadMcp} />
                  <div className="space-y-2.5" data-mcp-list>
                    {mcpServers.length === 0 ? (
                      <div className="bg-white/90 rounded-2xl border border-dashed border-indigo-200 py-10 text-center text-xs text-slate-500">
                        No external MCP servers configured in <span className="font-mono">mcp.json</span> yet. Click <strong>Add MCP Server</strong> or <strong>Import Claude / Cursor mcp.json</strong>.
                      </div>
                    ) : (
                      mcpServers.map(({ status: st, config: cfg }) => (
                        <div key={st.name} data-mcp-server={st.name} className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs flex flex-wrap items-center justify-between gap-3">
                          <div className="min-w-0">
                            <div className="flex items-center gap-2">
                              <span className="font-bold text-xs text-slate-900">{st.name}</span>
                              <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-indigo-50 text-[#635BFF]">{st.transport}</span>
                              <span className={`text-[10px] font-bold px-2 py-0.5 rounded-full ${st.connected ? 'bg-emerald-50 text-emerald-700' : st.enabled ? 'bg-amber-50 text-amber-700' : 'bg-slate-100 text-slate-500'}`}>
                                {st.connected ? `Connected (${st.tools.length} tools${st.skills.length ? `, ${st.skills.length} skills` : ''})` : st.auth_required ? 'OAuth Required' : st.enabled ? 'Disconnected' : 'Disabled'}
                              </span>
                            </div>
                            <p className="text-[11px] font-mono text-slate-500 mt-1 truncate max-w-xl">{st.url_or_cmd}</p>
                            {st.error && <p className="text-[11px] text-rose-600 mt-0.5">{st.error}</p>}
                          </div>
                          <div className="flex items-center gap-1.5">
                            {st.auth_required && cfg.url && (
                              <button onClick={async () => {
                                const cid = prompt('OAuth Client ID for ' + st.name, 'arh-desktop');
                                if (!cid) return;
                                try { await api.authOAuthStart(st.name, cfg.url, cid); await api.mcpReconnect(st.name); reloadMcp(); } catch (e) { alert(String(e)); }
                              }} className="text-[11px] font-semibold px-2.5 py-1 rounded-xl bg-amber-500 text-white cursor-pointer">Sign in (OAuth 2.1)</button>
                            )}
                            <button onClick={async () => { await api.mcpSaveServer(st.name, { ...cfg, enabled: !st.enabled }); reloadMcp(); }} className="text-[11px] font-semibold px-2.5 py-1 rounded-xl border border-indigo-100 hover:bg-indigo-50 text-slate-600 cursor-pointer">
                              {st.enabled ? 'Disable' : 'Enable'}
                            </button>
                            <button onClick={async () => { await api.mcpReconnect(st.name); reloadMcp(); }} className="text-[11px] font-semibold px-2.5 py-1 rounded-xl border border-indigo-100 hover:bg-indigo-50 text-slate-600 cursor-pointer">
                              Reconnect
                            </button>
                            <button onClick={async () => { if (!confirm(`Remove MCP server "${st.name}"?`)) return; await api.mcpRemoveServer(st.name); reloadMcp(); }} className="p-1.5 rounded-xl border border-rose-100 hover:bg-rose-50 text-rose-500 cursor-pointer" title="Remove">
                              <X className="w-3.5 h-3.5" />
                            </button>
                          </div>
                        </div>
                      ))
                    )}
                  </div>

                  {/* ARH as Scoped Local MCP 2.0 Server (Step 5) */}
                  {arhMcpInfo && (
                    <div className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs space-y-2.5">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div>
                          <div className="flex items-center gap-2">
                            <h3 className="text-xs font-bold text-slate-900">ARH Local MCP 2.0 Server</h3>
                            <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-emerald-50 text-emerald-700">Listening</span>
                          </div>
                          <p className="text-[11px] font-mono text-slate-500 mt-0.5">{arhMcpInfo.url}</p>
                        </div>
                        <button
                          type="button"
                          onClick={() => {
                            navigator.clipboard?.writeText(arhMcpInfo.claude_config_snippet || '');
                            setMcpCopied(true);
                            setTimeout(() => setMcpCopied(false), 1800);
                          }}
                          className="text-[11px] font-semibold px-3 py-1.5 rounded-xl bg-indigo-50 hover:bg-indigo-100 text-[#635BFF] cursor-pointer"
                        >
                          {mcpCopied ? 'Copied mcp.json!' : 'Copy mcp.json Snippet'}
                        </button>
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        {(arhMcpInfo.exposed_scopes || []).map((sc) => (
                          <span key={sc} className="text-[10px] font-mono px-2 py-0.5 rounded-lg bg-[#FAF9FE] text-slate-700 border border-indigo-100">
                            {sc}
                          </span>
                        ))}
                      </div>
                    </div>
                  )}
                      </div>
                    </div>
                  </div>
                  )}

                  {/* Built-in & Host Gateway Tools Summary */}
                  <div className="bg-white/95 rounded-2xl p-4 border border-indigo-100/80 shadow-xs">
                    <h3 className="text-xs font-bold text-slate-900 mb-2">Active Tools in Gateway ({realTools.length})</h3>
                    <div className="flex flex-wrap gap-1.5">
                      {realTools.map((t) => (
                        <span key={t.name} title={t.description} className="text-[11px] font-mono px-2 py-0.5 rounded-lg bg-indigo-50/70 text-slate-700 border border-indigo-100">
                          {t.name} <span className="text-[9px] text-[#635BFF] uppercase">{t.risk}</span>
                        </span>
                      ))}
                    </div>
                  </div>
                </div>

                {/* Add MCP Server Modal */}
                {isAddPluginModalOpen && (
                  <div className="fixed inset-0 z-50 bg-slate-900/30 backdrop-blur-xs flex items-center justify-center p-4">
                    <form onSubmit={doSave} className="bg-white rounded-2xl border border-indigo-100 shadow-2xl max-w-md w-full p-5 space-y-3">
                      <div className="flex items-center justify-between">
                        <h3 className="text-sm font-bold text-slate-900">Add MCP 2.0 / Stdio Server</h3>
                        <button type="button" onClick={() => setIsAddPluginModalOpen(false)} className="text-slate-400 hover:text-slate-600 cursor-pointer"><X className="w-4 h-4" /></button>
                      </div>
                      <label className="block text-xs">
                        <span className="text-slate-500 font-semibold">Server Name</span>
                        <input required value={mcpForm.name} onChange={(e) => setMcpForm({ ...mcpForm, name: e.target.value })} placeholder="e.g. github, notion, linear" className="mt-1 w-full border border-indigo-100 rounded-xl px-3 py-1.5 text-xs outline-none focus:border-[#635BFF]" />
                      </label>
                      <label className="block text-xs">
                        <span className="text-slate-500 font-semibold">Transport</span>
                        <select value={mcpForm.transport} onChange={(e) => setMcpForm({ ...mcpForm, transport: e.target.value })} className="mt-1 w-full border border-indigo-100 rounded-xl px-3 py-1.5 text-xs bg-white">
                          <option value="http">MCP 2.0 Streamable HTTP (Remote / Stateless)</option>
                          <option value="stdio">Local Stdio Subprocess (npx / python / uvx)</option>
                        </select>
                      </label>
                      {mcpForm.transport === 'http' ? (
                        <label className="block text-xs">
                          <span className="text-slate-500 font-semibold">Endpoint URL</span>
                          <input required value={mcpForm.url} onChange={(e) => setMcpForm({ ...mcpForm, url: e.target.value })} placeholder="https://api.example.com/mcp" className="mt-1 w-full border border-indigo-100 rounded-xl px-3 py-1.5 text-xs outline-none focus:border-[#635BFF]" />
                        </label>
                      ) : (
                        <>
                          <label className="block text-xs">
                            <span className="text-slate-500 font-semibold">Command</span>
                            <input required value={mcpForm.command} onChange={(e) => setMcpForm({ ...mcpForm, command: e.target.value })} placeholder="npx or python" className="mt-1 w-full border border-indigo-100 rounded-xl px-3 py-1.5 text-xs outline-none focus:border-[#635BFF]" />
                          </label>
                          <label className="block text-xs">
                            <span className="text-slate-500 font-semibold">Arguments (space-separated)</span>
                            <input value={mcpForm.args} onChange={(e) => setMcpForm({ ...mcpForm, args: e.target.value })} placeholder="-y @modelcontextprotocol/server-filesystem C:\path" className="mt-1 w-full border border-indigo-100 rounded-xl px-3 py-1.5 text-xs outline-none focus:border-[#635BFF]" />
                          </label>
                        </>
                      )}
                      <div className="flex justify-end gap-2 pt-2">
                        <button type="button" onClick={() => setIsAddPluginModalOpen(false)} className="px-3.5 py-1.5 rounded-xl border border-indigo-100 text-xs font-semibold text-slate-600 cursor-pointer">Cancel</button>
                        <button type="submit" disabled={mcpBusy} className="px-4 py-1.5 rounded-xl bg-gradient-to-r from-[#7C69EF] to-[#635BFF] text-white text-xs font-semibold cursor-pointer">Save &amp; Connect</button>
                      </div>
                    </form>
                  </div>
                )}
              </div>
            );
          })()}
          {/* VIEW: CLICKUP-STYLE PERSONAL SPACE & FOLDER WORKSPACE */}
          {activeView === 'space-detail' && currentSpace && (
            <div className="flex-1 p-5 sm:p-6 flex flex-col" style={UNIFIED_CANVAS_BG}>
              <div className="flex flex-wrap items-center justify-between gap-3 mb-5">
                <div className="flex items-center gap-3">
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
                  <Sparkles className="w-4 h-4 text-[#635BFF]" />
                  <div>
                    <h1 className="text-base font-bold text-slate-900 leading-tight">
                      {activeChatThread?.title || 'New chat'}
                    </h1>
                    <p className="text-[11px] text-slate-500">
                      {activeChatThread?.spaceId && spacesList.find((x) => x.id === activeChatThread.spaceId) && (
                        <><button onClick={() => openSpace(activeChatThread.spaceId)} className="font-semibold text-[#635BFF] hover:underline">{spacesList.find((x) => x.id === activeChatThread.spaceId).name}</button> · </>
                      )}
                      {(() => { const n = chatMessages.filter((m) => m.sender === 'user').length; return `${n} message${n === 1 ? '' : 's'}`; })()}
                    </p>
                  </div>
                </div>
                <button
                  onClick={newChat}
                  className="text-xs font-semibold text-[#635BFF] bg-white/90 hover:bg-white border border-indigo-100 px-3 py-1.5 rounded-xl shadow-2xs transition"
                >
                  New chat
                </button>
              </div>

              {/* Chat Thread */}
              <div className="flex-1 overflow-y-auto py-5 space-y-5 max-w-3xl w-full mx-auto">
                {chatMessages.length === 0 && (
                  <p className="text-center text-xs text-slate-400 pt-10">Start the conversation below.</p>
                )}
                {chatMessages.map((msg) =>
                  msg.sender === 'user' ? (() => {
                    const txt = String(msg.text || '');
                    const isLong = txt.split('\n').length > 6 || txt.length > 480;
                    const isExpanded = !!expandedUserMsgIds[msg.id];
                    return (
                    <div key={msg.id} className="flex flex-col items-end">
                      <div className="relative m-active-tint border border-[#e6e7f0] text-slate-800 text-xs sm:text-[13px] font-medium px-4 py-2.5 rounded-2xl rounded-tr-sm max-w-[85%] shadow-2xs leading-relaxed">
                        <div className={`whitespace-pre-wrap break-words ${isLong && !isExpanded ? 'max-h-40 overflow-hidden' : ''}`}>
                          {txt}
                        </div>
                        {isLong && !isExpanded && (
                          <div className="pointer-events-none absolute inset-x-0 bottom-0 h-12 rounded-b-2xl bg-gradient-to-t from-[#f6f6fb] via-[#f6f6fb]/80 to-transparent" />
                        )}
                        {isLong && (
                          <button
                            type="button"
                            onClick={() => setExpandedUserMsgIds((prev) => ({ ...prev, [msg.id]: !isExpanded }))}
                            className="relative z-10 mt-1.5 inline-flex items-center gap-1 text-[11px] font-semibold text-[#635BFF] hover:underline cursor-pointer"
                          >
                            {isExpanded ? <><ChevronUp className="w-3 h-3" />Show less</> : <><ChevronDown className="w-3 h-3" />Show full message</>}
                          </button>
                        )}
                      </div>
                      <div className="flex items-center gap-2 mt-1 px-1 text-[10px] font-medium text-slate-400">
                        <span>{msg.sentAt}</span>
                        <button
                          type="button"
                          onClick={() => copyMessage(msg.id, msg.text)}
                          title="Copy message"
                          aria-label="Copy message"
                          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md hover:bg-indigo-50 hover:text-[#635BFF] transition cursor-pointer"
                        >
                          {copiedMsgId === msg.id ? <><Check className="w-3 h-3 text-[#635BFF]" /><span className="text-[#635BFF]">Copied</span></> : <><CopyIcon className="w-3 h-3" /><span>Copy</span></>}
                        </button>
                      </div>
                    </div>
                    );
                  })() : (
                    <div key={msg.id} className="flex items-start gap-3">
                      <div className="w-7 h-7 rounded-full bg-white border border-[#e6e7f0] flex items-center justify-center shrink-0 mt-0.5 shadow-2xs">
                        <WokSpaceLogo className="w-5 h-5" />
                      </div>
                      <div className="flex-1 min-w-0 space-y-3 text-xs sm:text-[13px] text-slate-800 leading-relaxed py-0.5">
                        {msg.thinking && (() => {
                          const isThinkingOpen = expandedThinkingIds[msg.id] !== false;
                          return (
                            <div className="bg-white border border-[#e6e7f0] rounded-xl overflow-hidden text-slate-600 select-text shadow-2xs">
                              <button
                                type="button"
                                onClick={() =>
                                  setExpandedThinkingIds((prev) => ({
                                    ...prev,
                                    [msg.id]: !isThinkingOpen
                                  }))
                                }
                                className="w-full px-3.5 py-2 flex items-center justify-between text-left hover:bg-[#f6f6fb] transition cursor-pointer"
                              >
                                <div className="flex items-center gap-2 min-w-0">
                                  <span className="w-2 h-2 rounded-full shrink-0" style={{ background: 'var(--m-brand-grad)' }} />
                                  <span className="text-xs font-medium text-slate-800 truncate">
                                    {msg.thinking.durationLabel || (msg.thinking.ms ? `Thought for ${Math.max(1, Math.round(msg.thinking.ms / 1000))}s` : 'Thinking…')}
                                  </span>
                                  {(msg.thinking.steps?.length || 0) > 0 && (
                                    <span className="text-[11px] text-slate-400 shrink-0">· {msg.thinking.steps.length} step{msg.thinking.steps.length === 1 ? '' : 's'}</span>
                                  )}
                                  <span className="text-[10px] font-medium bg-[#f6f6fb] border border-[#e6e7f0] text-slate-500 px-1.5 py-0.2 rounded-full shrink-0">
                                    Read-only
                                  </span>
                                </div>
                                <span className="text-[11px] text-slate-400 shrink-0 ml-2">
                                  {isThinkingOpen ? 'Hide' : 'Show'}
                                </span>
                              </button>

                              {isThinkingOpen && (
                                <div className="px-3.5 pb-3 pt-2 border-t border-[#e6e7f0] space-y-1.5 max-h-60 overflow-y-auto text-[11.5px] text-slate-600">
                                  {msg.thinking.raw && (
                                    <pre className="whitespace-pre-wrap break-words font-mono text-[11px] text-slate-500 border-l-2 border-[#e6e7f0] pl-2.5">{msg.thinking.raw.trim()}</pre>
                                  )}
                                  {(msg.thinking.steps || []).map((step, sIdx) => {
                                    const StepIcon =
                                      step.kind === 'cmd'
                                        ? Terminal
                                        : step.kind === 'file'
                                        ? FileText
                                        : step.kind === 'progress'
                                        ? Check
                                        : Puzzle;
                                    return (
                                      <div key={sIdx} className="flex items-center gap-2 px-2.5 py-1 rounded-lg border border-[#e6e7f0] bg-[#f6f6fb] font-mono text-[11px]">
                                        <StepIcon className={`w-3.5 h-3.5 shrink-0 ${step.kind === 'progress' ? 'text-emerald-600' : 'text-[#6d57ff]'}`} />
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
                          <>
                          <div className="md text-slate-700" dangerouslySetInnerHTML={{ __html: md(msg.realText || '') + (msg.streaming ? '<span class="cursor"></span>' : '') }} />
                          {msg.action?.kind === 'needs_space' && activeChatThread && (
                            msg.action.done ? (
                              <div className="text-[11px] font-semibold text-emerald-700 bg-emerald-50 border border-emerald-100 rounded-lg px-2.5 py-1.5 inline-flex items-center gap-1.5">
                                <Check className="w-3 h-3" />Moved to {msg.action.spaceName}
                              </div>
                            ) : (
                              <div className="rounded-xl border border-indigo-100 bg-indigo-50/40 p-2.5 space-y-2">
                                <p className="text-[11px] font-bold uppercase tracking-wide text-slate-500">Move this chat to a Space</p>
                                <div className="flex flex-wrap gap-1.5">
                                  {spacesList.map((sp) => (
                                    <button key={sp.id} type="button" data-move-space={sp.id} onClick={() => moveChatToSpace(activeChatThread.id, msg.id, sp.id)}
                                      className="px-2.5 py-1 rounded-lg bg-white border border-indigo-100 hover:border-[#635BFF] hover:text-[#635BFF] text-xs font-semibold text-slate-700 transition cursor-pointer">
                                      {sp.name}
                                    </button>
                                  ))}
                                  <button type="button" onClick={() => { setPendingMove({ threadId: activeChatThread.id, msgId: msg.id }); setIsNewSpaceOpen(true); }}
                                    className="px-2.5 py-1 rounded-lg bg-[#635BFF] hover:bg-[#5249e6] text-white text-xs font-semibold transition cursor-pointer">
                                    + New space
                                  </button>
                                </div>
                                {spacesList.length === 0 && <p className="text-[11px] text-slate-500">No Spaces yet. Create one and this request runs there.</p>}
                              </div>
                            )
                          )}
                          {msg.agentJob && renderAgentJob(msg)}
                          </>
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
                          <span>{msg.sentAt}</span>
                          {msg.modelUsed && (<>
                            <span>·</span>
                            <span className="inline-flex items-center gap-1 text-[#635BFF] font-semibold">
                              <Sparkles className="w-2.5 h-2.5" />
                              <span>{msg.modelUsed}</span>
                            </span>
                          </>)}
                          {msg.outputTokens && (<>
                            <span>·</span>
                            <span className="font-mono text-slate-500">{msg.outputTokens}</span>
                          </>)}
                          {msg.streaming && <span className="text-[#635BFF]">writing…</span>}
                          <span className="inline-flex items-center gap-1.5 ml-auto">
                            {!msg.streaming && (
                              <button
                                type="button"
                                onClick={() => copyMessage(msg.id, msg.realText ?? [msg.intro, ...(msg.sections || []).map((s) => `${s.title}\n${(s.bullets || []).join('\n')}`)].filter(Boolean).join('\n\n'))}
                                title="Copy message"
                                aria-label="Copy message"
                                className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md hover:bg-indigo-50 hover:text-[#635BFF] transition cursor-pointer"
                              >
                                {copiedMsgId === msg.id ? <><Check className="w-3 h-3 text-[#635BFF]" /><span className="text-[#635BFF]">Copied</span></> : <><CopyIcon className="w-3 h-3" /><span>Copy</span></>}
                              </button>
                            )}
                            {!msg.streaming && msg.isError && activeChatThread && (<>
                              <button type="button" onClick={() => retryThreadError(activeChatThread.id, msg.id)}
                                className="px-2 py-0.5 rounded-md bg-indigo-50 hover:bg-indigo-100 text-[#635BFF] font-semibold transition cursor-pointer">
                                Retry
                              </button>
                              {llmProviders.some((p) => p.id === 'ollama') && modelChoice?.provider !== 'ollama' && (
                                <button type="button" onClick={() => retryThreadError(activeChatThread.id, msg.id, { provider: 'ollama', model: '' })}
                                  className="px-2 py-0.5 rounded-md bg-slate-100 hover:bg-slate-200 text-slate-700 font-semibold transition cursor-pointer">
                                  Retry with Ollama
                                </button>
                              )}
                            </>)}
                          </span>
                        </div>
                      </div>
                    </div>
                  )
                )}
              </div>

              {/* Bottom Chat Composer */}
              <div className="max-w-3xl w-full mx-auto pt-2 relative">
                <ComposerPalette
                  trigger={chatAssist.trigger}
                  placement="top"
                  threads={chatThreads}
                  activeThreadId={activeChatThreadId}
                  spaces={spacesList}
                  tools={realTools}
                  onPickSlash={chatAssist.onPickSlash}
                  onPickMention={chatAssist.onPickMention}
                  onClose={() => chatAssist.setTrigger(null)}
                  selectedIndex={chatAssist.selectedIndex}
                  onCountChange={(c) => { chatAssist.countRef.current = c; }}
                  onSelectByIndexRef={chatAssist.selectByIndexRef}
                />
                <form
                  onSubmit={handleSendChat}
                  className="m-composer-ring"
                >
                  <div className="m-composer-inner px-3 py-2 flex flex-col gap-1">
                    <ComposerActiveChips
                      activeSlash={chatAssist.activeSlash}
                      onClearSlash={() => chatAssist.setActiveSlash(null)}
                      mentions={chatAssist.mentions}
                      onRemoveMention={(mid) => chatAssist.setMentions((prev) => prev.filter((m) => m.id !== mid))}
                      attachedFiles={attachedFiles}
                      onRemoveFile={(idx) => setAttachedFiles((prev) => prev.filter((_, i) => i !== idx))}
                      designSystem={designSystem}
                      onClearDesignSystem={() => setDesignSystem(null)}
                      researchEnabled={researchEnabled}
                      onClearResearch={() => setResearchEnabled(false)}
                    />
                    <div className="flex items-end gap-2">
                      {renderPlusMenu('top')}
                      <textarea
                        ref={chatInputRef}
                        rows={1}
                        value={chatInput}
                        onChange={(e) => {
                          const v = e.target.value;
                          setChatInput(v);
                          autoResizeTextarea(e.target, 220);
                          chatAssist.syncTrigger(v, e.target.selectionStart);
                        }}
                        onClick={(e) => chatAssist.syncTrigger(e.currentTarget.value, e.currentTarget.selectionStart)}
                        onKeyUp={(e) => {
                          if (!['ArrowUp', 'ArrowDown', 'Enter', 'Tab', 'Escape'].includes(e.key)) {
                            chatAssist.syncTrigger(e.currentTarget.value, e.currentTarget.selectionStart);
                          }
                        }}
                        onKeyDown={(e) => {
                          if (chatAssist.handleKeyDown(e)) return;
                          if (e.key === 'Enter' && !e.shiftKey) {
                            e.preventDefault();
                            handleSendChat(e);
                          }
                        }}
                        placeholder={
                          chatAssist.activeSlash
                            ? `${chatAssist.activeSlash.cmd}: ${chatAssist.activeSlash.desc}`
                            : 'Ask me anything... (/ for commands, @ to mention)'
                        }
                        className="flex-1 resize-none text-xs sm:text-sm text-slate-800 placeholder:text-slate-400 focus:outline-none bg-transparent py-1 max-h-56 overflow-y-auto leading-relaxed"
                      />
                      <button
                        type="submit"
                        aria-label="Send"
                        disabled={!chatInput.trim() && !chatAssist.activeSlash && !chatAssist.mentions.length}
                        className="w-8 h-8 rounded-full m-brand-btn hover:opacity-95 disabled:opacity-40 flex items-center justify-center transition cursor-pointer shrink-0 shadow-xs"
                      >
                        <ArrowUp className="w-4 h-4" />
                      </button>
                    </div>
                  </div>
                </form>

                {renderModelEffortApprovalBar('chat')}
              </div>
            </div>
          )}

          {/* VIEW 4: DEDICATED TASKS PAGE (ClickUp-style multi-view) */}
          {activeView === 'tasks' && (
            <TasksPage
              spaces={spacesList}
              onReloadSpaces={reloadSpaces}
              onOpenSpace={openSpace}
              onAskTask={(task) => {
                const tid = sendToChat(
                  `Help me with task "${task.title}" (status: ${task.status || 'todo'}, priority: ${task.priority || 'none'}, due: ${task.due_on || 'unset'}).${task.body ? `\n\nNotes:\n${task.body}` : ''}`,
                  null,
                  true,
                  task.space_id,
                );
                if (tid) navigateTo('ai-chat', { threadId: tid });
              }}
            />
          )}

          {/* VIEW 5: SHEETS SPREADSHEET */}
          {activeView === 'sheets' && (
            <div className="flex-1 flex flex-col p-5 sm:p-6" style={UNIFIED_CANVAS_BG}>
              <div className="flex items-center justify-between mb-4">
                <div className="flex items-center gap-2.5">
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

        {/* ==================== RIGHT SIDE PANEL (Antigravity 2.0 UX) ==================== */}
        {isRightSidebarOpen && (
          <>
          <div
            role="separator"
            aria-orientation="vertical"
            aria-label="Drag to resize side panel"
            onMouseDown={(e) => { setRightPanelWidth(panelW); resizingRef.current = true; document.body.style.cursor = 'col-resize'; document.body.style.userSelect = 'none'; e.preventDefault(); }}
            onDoubleClick={() => setRightPanelWidth(380)}
            className="hidden md:flex w-1.5 cursor-col-resize items-center justify-center group bg-white hover:bg-slate-100 active:bg-slate-200 transition-colors shrink-0"
            title="Drag to resize panel · double-click to reset"
          >
            <span className="h-8 w-0.5 rounded-full bg-slate-200 group-hover:bg-slate-400" />
          </div>
          <RightPanel
            width={panelW}
            panelState={activePanelState}
            onPatchPanelState={patchPanelState}
            onClose={() => setIsRightSidebarOpen(false)}
            thread={effectiveThread}
            sessionKey={activeSessionKey}
            draftSessionKey={draftSessionKey}
            jobs={realJobs}
            artifacts={realArtifacts}
            tools={realTools}
            modifiedFiles={activeModifiedFiles}
            onClearModifiedFiles={clearModifiedFiles}
            sideQuestions={activeSideQuestions}
            onAddSideQuestion={addSideQuestion}
            onClearSideQuestions={clearSideQuestions}
            plugins={marketplaceItems}
            mcpServers={mcpServers}
            onTogglePlugin={togglePluginInstall}
            onRefreshMcp={reloadMcp}
            modelChoice={modelChoice}
            effort={selectedEffort}
            onOpenFullPlugins={() => navigateTo('plugins')}
            pendingBrowserUrl={pendingBrowserNav.sessionKey === activeSessionKey ? pendingBrowserNav.url : ''}
            onConsumedBrowserUrl={() => setPendingBrowserNav({ sessionKey: '', url: '' })}
            onOverlayChange={setRightOverlayOpen}
            overlayOpen={
              isSearchOpen ||
              isProfileModalOpen ||
              isNotificationsOpen ||
              isAddPluginModalOpen ||
              isNewProjectModalOpen ||
              isNewSpaceOpen ||
              topOverlayOpen ||
              rightOverlayOpen ||
              composerOverlayOpen ||
              spaceOverlayOpen ||
              openControlMenu !== null ||
              chatMenu !== null ||
              Boolean(homeAssist.trigger || chatAssist.trigger)
            }
          />
          </>
        )}
          </div>
        </div>
        {/* Alerts tray (opened from the bell in the right rail) */}
              {/* Agent Notifications Slide-Over Tray */}
        {isNotificationsOpen && (
          <>
            <div
              onClick={() => setIsNotificationsOpen(false)}
              className="fixed inset-0 z-30 bg-slate-900/15 backdrop-blur-[1px]"
            />
            <div className="fixed top-2 right-14 z-40 w-[340px] sm:w-[390px] max-h-[82vh] bg-white/95 backdrop-blur-xl rounded-2xl shadow-2xl shadow-indigo-950/15 border border-indigo-100 flex flex-col overflow-hidden">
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
                      Tasks, approvals, replies, outputs & memory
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
                  { id: 'needs', label: 'Needs you' },
                  { id: 'completed', label: 'Done' },
                  { id: 'failed', label: 'Failed' },
                  { id: 'artifact', label: 'Outputs' },
                  { id: 'memory', label: 'Memory' },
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
                {agentNotifications.length === 0 && (
                  <p className="text-center text-xs text-slate-400 py-10">No alerts yet. Finished tasks, approvals, replies and new outputs show up here.</p>
                )}
                {agentNotifications
                  .filter(
                    (n) =>
                      notificationFilter === 'All' ||
                      (notificationFilter === 'needs' ? n.type === 'approval' || n.type === 'question' : n.type === notificationFilter)
                  )
                  .map((notif) => {
                    const badgeColors =
                      notif.type === 'completed'
                        ? 'bg-emerald-50 text-emerald-700 border-emerald-200/80'
                        : notif.type === 'failed'
                        ? 'bg-rose-50 text-rose-700 border-rose-200/80'
                        : notif.type === 'approval' || notif.type === 'question'
                        ? 'bg-amber-50 text-amber-700 border-amber-200/80'
                        : notif.type === 'memory'
                        ? 'bg-indigo-50 text-[#635BFF] border-indigo-200/80'
                        : 'bg-pink-50 text-pink-700 border-pink-200/80';

                    const IconComp =
                      notif.type === 'completed'
                        ? CheckCircle2
                        : notif.type === 'failed'
                        ? X
                        : notif.type === 'approval' || notif.type === 'question'
                        ? Zap
                        : notif.type === 'memory'
                        ? Layers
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
                            <span className="text-[10px] text-slate-400">{agoText(notif.at)}</span>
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
                              onClick={(e) => handleApproveNotification(e, notif, true)}
                              className="bg-gradient-to-r from-[#7C69EF] to-[#635BFF] hover:opacity-95 text-white text-[11px] font-semibold px-3 py-1 rounded-xl shadow-2xs transition cursor-pointer"
                            >
                              Approve
                            </button>
                            <button
                              type="button"
                              onClick={(e) => handleApproveNotification(e, notif, false)}
                              className="text-[11px] font-semibold text-slate-600 hover:text-rose-600 px-2 py-1 rounded-xl hover:bg-white transition cursor-pointer"
                            >
                              Deny
                            </button>
                            {notif.error && <span className="text-[10px] text-rose-600">{notif.error}</span>}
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


        {/* Right rail: separate icons for the browser and for task progress / outputs / context */}
      </div>
    </div>
  );
}