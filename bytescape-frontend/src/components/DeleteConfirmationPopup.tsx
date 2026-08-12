import { useEffect, useRef } from "react";

interface DeleteConfirmationPopupProps {
  title: string;
  name: string;
  warning: string;
  error?: string | null;
  onCancel: () => void;
  onConfirm: () => void;
}

/**
 * Shared delete confirmation (feed spec §4.2 / D4).
 *
 * Cancel gets default focus (Enter = Cancel), Escape cancels, Tab cycles the
 * two buttons, and the overlay click does nothing — the choice is explicit.
 */
export function DeleteConfirmationPopup({
  title,
  name,
  warning,
  error,
  onCancel,
  onConfirm,
}: DeleteConfirmationPopupProps) {
  const cancelRef = useRef<HTMLButtonElement>(null);
  const deleteRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    cancelRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onCancel();
      } else if (e.key === "Tab") {
        // Focus trap: cycle between the two buttons only.
        const focusables = [cancelRef.current, deleteRef.current].filter(
          (el): el is HTMLButtonElement => el !== null,
        );
        if (focusables.length < 2) return;
        const first = focusables[0]!;
        const last = focusables[focusables.length - 1]!;
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onCancel]);

  return (
    <div className="popup-overlay">
      <div className="popup" role="dialog" aria-modal="true" aria-label={title}>
        <h3 className="popup-title">{title}</h3>
        <div className="popup-name">{name}</div>
        <p className="popup-warning">{warning}</p>
        {error && <p className="popup-error">{error}</p>}
        <div className="popup-actions">
          <button ref={cancelRef} className="popup-cancel" onClick={onCancel}>
            Cancel
          </button>
          <button ref={deleteRef} className="popup-delete" onClick={onConfirm}>
            🔴 DELETE
          </button>
        </div>
      </div>
    </div>
  );
}
