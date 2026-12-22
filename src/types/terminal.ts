export type TerminalDockPosition = 'left' | 'bottom';

export type AssistantId = 'agy' | 'claude' | 'codex' | 'opencode' | 'pi' | 'grok';

export type TerminalProfileId = 'shell' | AssistantId;

export type RegistrationScope = 'project' | 'global';

export interface TerminalSessionInfo {
  sessionId: string;
  profile: TerminalProfileId;
  title: string;
  cwd: string;
  projectRoot: string | null;
}

export interface TerminalTabItem extends TerminalSessionInfo {
  exited: boolean;
  exitCode: number | null;
  detectedProfile: TerminalProfileId;
  initialCols?: number;
  initialRows?: number;
}

export interface TerminalOutputPayload {
  sessionId: string;
  dataB64: string;
}

export interface TerminalExitPayload {
  sessionId: string;
  exitCode: number | null;
}

export interface TerminalAgentChangedPayload {
  sessionId: string;
  detectedProfile: TerminalProfileId;
}

export interface TerminalSpawnRequest {
  cwd?: string | null;
  projectRoot?: string | null;
  cols?: number;
  rows?: number;
  profile?: TerminalProfileId;
  args?: string[];
}

export interface ResolvedCliBinary {
  found: boolean;
  isFallback: boolean;
  command: string;
  path: string | null;
  source?: string | null;
}

export interface AssistantStatus {
  id: AssistantId;
  name: string;
  command: string;
  installed: boolean;
  supportsMcp: boolean;
  binaryPath: string | null;
  version: string | null;
  mcpProjectConfigured: boolean;
  mcpGlobalConfigured: boolean;
  skillsInstalledCount: number;
  skillsTotalCount: number;
  installCommand: string;
  docsUrl: string;
}

export interface AssistantEnvironmentStatus {
  cli: ResolvedCliBinary;
  projectRoot: string | null;
  assistants: AssistantStatus[];
}

export interface AssistantSetupRequest {
  assistant: AssistantId;
  scope: RegistrationScope;
  projectRoot?: string | null;
  registerMcp: boolean;
  installSkills: boolean;
  allowWrite: boolean;
  allowResourceDownload: boolean;
}

export type SetupFileAction = 'create' | 'update' | 'unchanged';

export interface SetupFilePreview {
  path: string;
  format: 'json' | 'toml' | 'text';
  action: SetupFileAction;
  content: string;
  description?: string | null;
}

export interface AssistantSetupPreview {
  assistant: AssistantId;
  scope: RegistrationScope;
  files: SetupFilePreview[];
  skillsTargetDir: string | null;
  skillsCount: number;
  skillNames: string[];
  warnings: string[];
}

export interface AssistantSetupResult {
  assistant: AssistantId;
  scope: RegistrationScope;
  writtenFiles: string[];
  installedSkillsDir: string | null;
  installedSkillsCount: number;
  warnings: string[];
  environment: AssistantEnvironmentStatus;
}
