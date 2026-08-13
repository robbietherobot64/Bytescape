import { useEffect, useRef } from "react";

interface DeleteConfirmationPopupProps {
  open: boolean;
  title: string;
  itemName: string;
  error?: string | null;
  onCancel: () => void;
  onConfirm: () => void;
}

/**
 * Shared delete confirmation popup (feed spec §4.2 / D4).
 * Renders nothing when closed; cancel gets default focus, Escape cancels,
 * Tab cycles the two buttons. The overlay click does nothing — explicit choice.
 */
export function DeleteConfirmationPopup({
  open,
  title,
  itemName,
  error,
  onCancel,
  onConfirm,
}: DeleteConfirmationPopupProps) {
  const cancelRef = useRef<HTMLButtonElement>(null);
  const confirmRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    cancelRef.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onCancel();
      } else if (e.key === "Tab") {
        const focusables = [cancelRef.current, confirmRef.current].filter(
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
  }, [open, onCancel]);

  if (!open) return null;

  return (
    <div className="delete-overlay">
      <div className="delete-popup" role="dialog" aria-modal="true" aria-label={title}>
        <h3>{title}</h3>
        <div className="dp-item-name">{itemName}</div>
        <p className="dp-warning">This action cannot be undone.</p>
        {error && <p className="dp-warning" style={{ color: "var(--danger)" }}>{error}</p>}
        <div className="dp-actions">
          <button ref={cancelRef} className="dp-cancel" onClick={onCancel}>
            Cancel
          </button>
          <button ref={confirmRef} className="dp-confirm" onClick={onConfirm}>
            🔴 DELETE
          </button>
        </div>
      </div>
    </div>
  );
}
