import type { AuthStatus, IdentityInitResult, IdentityRecoveryFinalizeResult, IdentityRecoveryStartResult, IdentityRecoveryVerifyResult } from '../../types';

export interface SetLocalUsernameParams { username: string }
export interface IdentityInitRecoveryParams { passphrase: string }
export interface IdentityStartRecoveryParams { escrowBundle: string }
export interface IdentityVerifyRecoveryParams { challengeId: string; passphrase: string }

export interface IdentityProvider {
  setLocalUsername(params: SetLocalUsernameParams): Promise<AuthStatus>;
  createLocalIdentity(): Promise<AuthStatus>;
  identityInitFullRecovery(params: IdentityInitRecoveryParams): Promise<IdentityInitResult>;
  identityStartRecovery(params: IdentityStartRecoveryParams): Promise<IdentityRecoveryStartResult>;
  identityVerifyRecovery(params: IdentityVerifyRecoveryParams): Promise<IdentityRecoveryVerifyResult>;
  identityFinalizeRecovery(): Promise<IdentityRecoveryFinalizeResult>;
}
