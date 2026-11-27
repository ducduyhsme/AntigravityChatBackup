export type BackupProfile = "lite" | "standard" | "full";
export type BackupDestination = "local" | "cloud";
export type RestoreMode = "full" | "merge";
export type ConflictPolicy = "skip" | "overwrite" | "keepNewer";
export type ExportFormat = "markdown" | "json";

export interface AntigravityPaths {
  dataDir: string;
  uiConfigDir: string | null;
  defaultBackupDir: string;
}

export interface HubEndpoint {
  pid: number;
  httpPort: number | null;
  httpsPort: number | null;
  lsVersion: string | null;
  alive: boolean;
}

export interface RunningStatus {
  isRunning: boolean;
  activePids: number[];
  processNames: string[];
  hubEndpoints: HubEndpoint[];
}

export interface ConversationSummary {
  conversationId: string;
  title: string;
  preview: string;
  stepCount: number;
  lastModifiedTime: string;
  workspaceUris: string[];
  workspaceDisplay: string[];
  status: string;
  source: string;
  projectId: string;
  groupId: string;
  parentConversationId: string;
  dbSizeBytes: number;
  brainSizeBytes: number;
  hasBrain: boolean;
  hasTranscript: boolean;
}

export interface LocalArchiveEntry {
  fileName: string;
  path: string;
  sizeBytes: number;
  modifiedAt: string;
  encrypted: boolean;
  conversationCount: number | null;
  sourceOs: string | null;
  profile: string | null;
  note: string | null;
}

export interface SystemOverview {
  paths: AntigravityPaths;
  dataDirExists: boolean;
  running: RunningStatus;
  conversations: ConversationSummary[];
  totalDbBytes: number;
  totalBrainBytes: number;
  localArchives: LocalArchiveEntry[];
}

export interface ChatMessage {
  stepIndex: number;
  role: string;
  text: string;
  thinking: string | null;
  toolCalls: string[];
  timestamp: string | null;
  model: string | null;
}

export interface ArtifactEntry {
  relativePath: string;
  sizeBytes: number;
}

export interface ConversationPreview {
  conversationId: string;
  sourceKind: string;
  messages: ChatMessage[];
  artifacts: ArtifactEntry[];
}

export interface ArchiveManifest {
  formatVersion: number;
  createdAt: string;
  sourceOs: string;
  sourceHostname: string;
  sourceDataDir: string;
  profile: BackupProfile;
  includesUiLayout: boolean;
  encrypted: boolean;
  note: string | null;
  conversationCount: number;
  totalUncompressedBytes: number;
  fileHashes: Record<string, string>;
}

export interface ArchiveInspectResult {
  archivePath: string;
  archiveSizeBytes: number;
  encrypted: boolean;
  manifest: ArchiveManifest;
  catalog: {
    conversations: ConversationSummary[];
  };
}

export interface BackupOptions {
  outputPath: string;
  profile: BackupProfile;
  selectedIds: string[] | null;
  includeUiLayout: boolean;
  password: string | null;
  retentionKeep: number | null;
  note: string | null;
}

export interface BackupResult {
  archivePath: string;
  archiveSizeBytes: number;
  totalUncompressedBytes: number;
  conversationCount: number;
  fileCount: number;
  encrypted: boolean;
  prunedArchives: string[];
}

export interface PathMapping {
  fromPrefix: string;
  toPrefix: string;
}

export interface RestoreOptions {
  archivePath: string;
  password: string | null;
  mode: RestoreMode;
  selectedIds: string[] | null;
  conflictPolicy: ConflictPolicy;
  pathMappings: PathMapping[];
  restoreUiLayout: boolean;
  createSafetySnapshot: boolean;
  forceWhileRunning: boolean;
}

export interface RestoreDryRunPlan {
  sourceOs: string;
  targetOs: string;
  crossOsDetected: boolean;
  isAppRunning: boolean;
  activePids: number[];
  totalInArchive: number;
  willAdd: string[];
  willOverwrite: string[];
  willSkip: string[];
  detectedWorkspaceRoots: string[];
  suggestedMappings: PathMapping[];
}

export interface RestoreResult {
  mode: RestoreMode;
  addedCount: number;
  overwrittenCount: number;
  skippedCount: number;
  ftsChunksSynced: number;
  safetySnapshotPath: string | null;
  uiLayoutRestored: boolean;
}

export interface AppSettings {
  customDataDir: string;
  customBackupDir: string;
  defaultProfile: BackupProfile;
  defaultRetentionKeep: number;
}

export interface CloudStatus {
  hasOauthClient: boolean;
  clientIdPreview: string | null;
  connected: boolean;
  userEmail: string | null;
  driveFolderId: string | null;
  authFilePath: string;
}

export interface CloudArchiveEntry {
  fileId: string;
  name: string;
  sizeBytes: number;
  modifiedAt: string;
  webViewLink: string | null;
  sourceOs: string | null;
  conversationCount: number | null;
  profile: string | null;
  encrypted: boolean;
  note: string | null;
}

export interface BackupAndUploadResult {
  backup: BackupResult;
  cloudFile: CloudArchiveEntry;
  keptLocalCopy: boolean;
}

export interface OperationProgress {
  operation: string;
  stage: string;
  message: string;
  current: number;
  total: number;
  percent: number;
  detail: string | null;
  speedBytesPerSec: number | null;
  etaSeconds: number | null;
}
