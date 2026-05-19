import type { GuestbookEntry, ProfileLayout } from '../../types';

export interface SaveProfileLayoutParams {
  html: string;
  css: string;
  componentsJson?: string | null;
  stylesJson?: string | null;
  widgetData?: string | null;
  renderMode?: string | null;
  js?: string | null;
}
export interface SaveWidgetDataParams { data: string }
export interface AddGuestbookEntryParams { author: string; message: string }
export interface DeleteGuestbookEntryParams { id: string }

export interface WidgetProvider {
  getProfileLayout(): Promise<ProfileLayout | null>;
  saveProfileLayout(params: SaveProfileLayoutParams): Promise<void>;
  deleteProfileLayout(): Promise<void>;
  getWidgetData(): Promise<string | null>;
  saveWidgetData(params: SaveWidgetDataParams): Promise<void>;
  listGuestbookEntries(): Promise<GuestbookEntry[]>;
  addGuestbookEntry(params: AddGuestbookEntryParams): Promise<GuestbookEntry>;
  deleteGuestbookEntry(params: DeleteGuestbookEntryParams): Promise<void>;
}
