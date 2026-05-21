import type { ParseResult } from '../../types';

export interface ImportArchiveAutoParams { path: string }
export interface ImportArchiveMessagesParams { path: string }
export interface DebugZipContentsParams { path: string }
export interface ArchiveMessageImportResult { count: number }

export interface ImportProvider {
  importBlueskyPosts(): Promise<number>;
  importArchiveAuto(params: ImportArchiveAutoParams): Promise<ParseResult>;
  commitMemories(): Promise<number>;
  importArchiveMessages(params: ImportArchiveMessagesParams): Promise<ArchiveMessageImportResult>;
  debugZipContents(params: DebugZipContentsParams): Promise<string[]>;
}
