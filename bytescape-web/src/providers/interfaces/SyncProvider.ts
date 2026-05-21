export interface JoinSyncDocParams { ticketStr: string }
export interface SyncDocResult { ticket: string; namespace_id: string }
export interface WillowMigrationResult { scanned: number; migrated: number }

export interface SyncProvider {
  createSyncDoc(): Promise<SyncDocResult>;
  joinSyncDoc(params: JoinSyncDocParams): Promise<string>;
  migrateWillowPaths(): Promise<WillowMigrationResult>;
}
