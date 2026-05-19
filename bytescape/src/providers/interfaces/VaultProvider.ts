import type { BytescapeItem, VaultFile, VaultFileStats, VaultItemStats } from '../../types';

export interface ListVaultPostsPagedParams { limit: number; offset: number; source?: string | null }
export interface VaultFileDataParams { id: string }
export interface VaultUploadFromPathsParams { paths: string[] }
export interface VaultUploadFileParams { name: string; data: number[]; mimeType: string }
export interface ExportVaultDataParams { outputPath: string; includeMedia: boolean }
export interface ExportVaultDataResult { path: string; item_count: number; contact_count: number; message_count: number; media_count: number; size_bytes: number }
export interface VaultFileDeleteParams { id: string }
export interface PagedVaultResult { items: BytescapeItem[]; total: number }

export interface VaultProvider {
  listVaultPostsPaged(params: ListVaultPostsPagedParams): Promise<PagedVaultResult>;
  listVaultSources(): Promise<string[]>;
  vaultListFiles(): Promise<VaultFile[]>;
  vaultGetStats(): Promise<VaultFileStats>;
  getVaultStats(): Promise<VaultItemStats>;
  vaultGetFileData(params: VaultFileDataParams): Promise<number[]>;
  vaultGetThumbnail(params: VaultFileDataParams): Promise<number[]>;
  vaultUploadFilesFromPaths(params: VaultUploadFromPathsParams): Promise<VaultFile[]>;
  vaultUploadFile(params: VaultUploadFileParams): Promise<VaultFile>;
  vaultDeleteFile(params: VaultFileDeleteParams): Promise<void>;
  vaultDeduplicateFiles(): Promise<number>;
  countArchivePosts(): Promise<number>;
  exportVaultData(params: ExportVaultDataParams): Promise<ExportVaultDataResult>;
}
