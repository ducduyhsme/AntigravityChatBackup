import { invoke } from "@tauri-apps/api/core";
import type {
  ArchiveInspectResult,
  BackupOptions,
  BackupResult,
  ConversationPreview,
  ExportFormat,
  RestoreDryRunPlan,
  RestoreOptions,
  RestoreResult,
  SystemOverview,
} from "./types";

export const api = {
  scanSystem(customDataDir?: string, customBackupDir?: string): Promise<SystemOverview> {
    return invoke("cmd_scan_system", {
      customDataDir: customDataDir || null,
      customBackupDir: customBackupDir || null,
    });
  },

  previewLiveConversation(
    conversationId: string,
    customDataDir?: string,
  ): Promise<ConversationPreview> {
    return invoke("cmd_preview_live_conversation", {
      customDataDir: customDataDir || null,
      conversationId,
    });
  },

  inspectArchive(archivePath: string, password?: string | null): Promise<ArchiveInspectResult> {
    return invoke("cmd_inspect_archive", {
      archivePath,
      password: password || null,
    });
  },

  previewArchiveConversation(
    archivePath: string,
    conversationId: string,
    password?: string | null,
  ): Promise<ConversationPreview> {
    return invoke("cmd_preview_archive_conversation", {
      archivePath,
      password: password || null,
      conversationId,
    });
  },

  createBackup(
    options: BackupOptions,
    customDataDir?: string,
    customBackupDir?: string,
  ): Promise<BackupResult> {
    return invoke("cmd_create_backup", {
      customDataDir: customDataDir || null,
      customBackupDir: customBackupDir || null,
      options,
    });
  },

  planRestore(
    options: RestoreOptions,
    customDataDir?: string,
    customBackupDir?: string,
  ): Promise<RestoreDryRunPlan> {
    return invoke("cmd_plan_restore", {
      customDataDir: customDataDir || null,
      customBackupDir: customBackupDir || null,
      options,
    });
  },

  executeRestore(
    options: RestoreOptions,
    customDataDir?: string,
    customBackupDir?: string,
  ): Promise<RestoreResult> {
    return invoke("cmd_execute_restore", {
      customDataDir: customDataDir || null,
      customBackupDir: customBackupDir || null,
      options,
    });
  },

  exportConversation(params: {
    customDataDir?: string;
    archivePath?: string | null;
    password?: string | null;
    conversationId: string;
    format: ExportFormat;
    outputFile: string;
  }): Promise<void> {
    return invoke("cmd_export_conversation", {
      customDataDir: params.customDataDir || null,
      archivePath: params.archivePath || null,
      password: params.password || null,
      conversationId: params.conversationId,
      format: params.format,
      outputFile: params.outputFile,
    });
  },

  deleteArchive(archivePath: string): Promise<void> {
    return invoke("cmd_delete_archive", { archivePath });
  },

  openFolder(path: string): Promise<void> {
    return invoke("cmd_open_folder", { path });
  },
};
