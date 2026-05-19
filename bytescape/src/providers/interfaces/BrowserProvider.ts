export interface BrowserCreateParams { label: string; url: string }
export interface BrowserNavigateParams { label: string; url: string }
export interface BrowserEvalParams { label: string; js: string }
export interface BrowserShowAtParams { label: string; x: number; y: number; width: number; height: number }
export interface BrowserLabelParams { label: string }
export interface BrowserSetBoundsParams { label: string; x: number; y: number; width: number; height: number }

export interface BrowserProvider {
  browserCreate(params: BrowserCreateParams): Promise<void>;
  browserNavigate(params: BrowserNavigateParams): Promise<void>;
  browserEval(params: BrowserEvalParams): Promise<void>;
  browserShowAt(params: BrowserShowAtParams): Promise<void>;
  browserHide(params: BrowserLabelParams): Promise<void>;
  browserClose(params: BrowserLabelParams): Promise<void>;
  browserSetBounds(params: BrowserSetBoundsParams): Promise<void>;
}
