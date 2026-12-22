export type SidebarToolId = 'files' | 'search' | 'comments' | 'outline' | 'git' | 'remote' | 'dependencies' | 'terminal';

export interface SidebarState {
  topTools: SidebarToolId[];
  bottomTools: SidebarToolId[];
  activeTopTool: SidebarToolId | null;
  activeBottomTool: SidebarToolId | null;
  panelWidth: number;
  splitRatio: number;
  isOpen: boolean;
}

export interface OutlineItem {
  id: string;
  title: string;
  level: number;
  line: number;
  filePath: string;
  fileName: string;
  rawCommand?: string;
  kindLabel?: string;
  label?: string;
  starred?: boolean;
}

export interface SearchMatchItem {
  line: number;
  lineContent: string;
  matchStart: number;
  matchEnd: number;
  matchText: string;
}

export interface FileSearchResults {
  filePath: string;
  relativePath: string;
  fileName: string;
  matches: SearchMatchItem[];
}
