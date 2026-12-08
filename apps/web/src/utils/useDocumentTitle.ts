import { useEffect } from 'react';

/** Sets `document.title` to `<title> · Bytescape` (or plain `Bytescape` for
 *  the landing/empty title) while the screen is mounted, restoring the
 *  previous title on unmount. */
export function useDocumentTitle(title: string): void {
  useEffect(() => {
    const prev = document.title;
    document.title = title && title !== 'Bytescape' ? `${title} · Bytescape` : 'Bytescape';
    return () => {
      document.title = prev;
    };
  }, [title]);
}
