export type RelayStatus = 'connected' | 'syncing' | 'offline';

export interface RelaySyncStatus {
  status: RelayStatus;
  lastSync?: number | null;
  error?: string | null;
}

export interface RelayProvider {
  relaySyncStatus(): Promise<RelaySyncStatus>;
}
