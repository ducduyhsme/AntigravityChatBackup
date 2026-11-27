import { invoke } from "@tauri-apps/api/core";
import type {
  ArchiveInspectResult,
  BackupAndUploadResult,
  BackupOptions,
  BackupResult,
  CloudArchiveEntry,
  CloudStatus,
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

  cloudStatus(): Promise<CloudStatus> {
    return invoke("cmd_cloud_status");
  },

  cloudSaveOAuthClient(clientId: string, clientSecret: string): Promise<CloudStatus> {
    return invoke("cmd_cloud_save_oauth_client", { clientId, clientSecret });
  },

  cloudImportClientJson(jsonPath: string): Promise<CloudStatus> {
    return invoke("cmd_cloud_import_client_json", { jsonPath });
  },

  cloudLogin(clientId?: string | null, clientSecret?: string | null): Promise<CloudStatus> {
    return invoke("cmd_cloud_login", {
      clientId: clientId || null,
      clientSecret: clientSecret || null,
    });
  },

  cloudLogout(): Promise<CloudStatus> {
    return invoke("cmd_cloud_logout");
  },

  cloudListArchives(): Promise<CloudArchiveEntry[]> {
    return invoke("cmd_cloud_list_archives");
  },

  cloudUploadExisting(archivePath: string, password?: string | null): Promise<CloudArchiveEntry> {
    return invoke("cmd_cloud_upload_existing", {
      archivePath,
      password: password || null,
    });
  },

  cloudBackupAndUpload(
    options: BackupOptions,
    keepLocalCopy: boolean,
    customDataDir?: string,
    customBackupDir?: string,
  ): Promise<BackupAndUploadResult> {
    return invoke("cmd_cloud_backup_and_upload", {
      customDataDir: customDataDir || null,
      customBackupDir: customBackupDir || null,
      options,
      keepLocalCopy,
    });
  },

  cloudDownloadArchive(
    fileId: string,
    fileName: string,
    customBackupDir?: string,
  ): Promise<string> {
    return invoke("cmd_cloud_download_archive", {
      fileId,
      fileName,
      customBackupDir: customBackupDir || null,
    });
  },

  cloudDeleteArchive(fileId: string): Promise<void> {
    return invoke("cmd_cloud_delete_archive", { fileId });
  },
};
