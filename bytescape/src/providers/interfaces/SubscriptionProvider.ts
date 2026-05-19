import type { Subscription, MigrationResult } from '../../types';

export interface SubscriptionProvider {
  addSubscription(address: string, label?: string | null): Promise<Subscription>;
  removeSubscription(id: string): Promise<void>;
  listSubscriptions(): Promise<Subscription[]>;
  refreshSubscription(id: string): Promise<Subscription>;
  migrateFromPlatform(platform: string, instance: string, authToken?: string | null): Promise<MigrationResult>;
}
