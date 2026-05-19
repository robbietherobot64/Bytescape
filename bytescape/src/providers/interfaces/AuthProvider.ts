import type { AuthStatus, LinkedAccount } from '../../types';

export interface LoginParams { identifier: string; password: string }
export interface StartBlueskyOauthParams { handle: string }
export interface MastodonRegisterAppParams { instance: string }
export interface MastodonCompleteAuthParams { code: string }
export interface UnlinkAccountParams { protocol: string; identifier: string }
export interface LinkThreadiverseAccountParams { protocol: string; serverUrl: string; username: string; password?: string }

export interface AuthProvider {
  checkAuthStatus(): Promise<AuthStatus | null>;
  login(params: LoginParams): Promise<AuthStatus>;
  logout(): Promise<void>;
  startBlueskyOauth(params: StartBlueskyOauthParams): Promise<string>;
  cancelBlueskyOauth(): Promise<void>;
  logoutBluesky(): Promise<void>;
  mastodonRegisterApp(params: MastodonRegisterAppParams): Promise<string>;
  mastodonCompleteAuth(params: MastodonCompleteAuthParams): Promise<AuthStatus>;
  mastodonGetSession(): Promise<{ username: string; instance: string } | null>;
  mastodonDisconnect(): Promise<void>;
  listLinkedAccounts(): Promise<LinkedAccount[]>;
  unlinkAccount(params: UnlinkAccountParams): Promise<void>;
  linkThreadiverseAccount(params: LinkThreadiverseAccountParams): Promise<void>;
  deleteAccount(): Promise<void>;
}
