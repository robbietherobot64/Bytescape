export interface GetMediaBlobParams { hash: string }
export interface ResolveHlsVideoParams { playlistUrl: string }
export interface CancelVideoResolveParams { playlistUrl: string }
export interface ResolveBlobUrlsBatchParams { hashes: string[] }

export interface MediaProvider {
  getMediaBlob(params: GetMediaBlobParams): Promise<string>;
  getMediaServerPort(): Promise<number>;
  resolveHlsVideo(params: ResolveHlsVideoParams): Promise<string>;
  cancelVideoResolve(params: CancelVideoResolveParams): Promise<void>;
  resolveBlobUrlsBatch(params: ResolveBlobUrlsBatchParams): Promise<Record<string, string>>;
}
