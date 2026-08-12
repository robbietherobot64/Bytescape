import { useCallback, useEffect, useRef, useState } from "react";

interface ToastMsg { id: number; text: string; type: "success" | "error" }

let toastId = 0;

/**
 * Global toast system — one toast bus via bytescape:toast CustomEvent.
 * Mount once in FeedScreen.
 */
export function ToastContainer() {
  const [toasts, setToasts] = useState<ToastMsg[]>([]);
  const timerRef = useRef<Map<number, ReturnType<typeof setTimeout>>>(new Map());

  const remove = useCallback((id: number) => {
    const t = timerRef.current.get(id);
    if (t) { clearTimeout(t); timerRef.current.delete(id); }
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  useEffect(() => {
    const handler = (e: Event) => {
      const detail = (e as CustomEvent).detail as { text: string; type?: string };
      const id = ++toastId;
      const msg: ToastMsg = { id, text: detail.text, type: (detail.type as "success" | "error") ?? "success" };
      setToasts((prev) => [...prev, msg]);
      const t = setTimeout(() => remove(id), 3500);
      timerRef.current.set(id, t);
    };
    document.addEventListener("bytescape:toast", handler as EventListener);
    return () => document.removeEventListener("bytescape:toast", handler as EventListener);
  }, [remove]);

  if (toasts.length === 0) return null;

  return (
    <div className="toast-container">
      {toasts.map((t) => (
        <div key={t.id} className={`toast toast-${t.type}`}>{t.text}</div>
      ))}
    </div>
  );
}

/** Dispatch a toast event. */
export function showToast(text: string, type: "success" | "error" = "success") {
  document.dispatchEvent(new CustomEvent("bytescape:toast", { detail: { text, type } }));
}
