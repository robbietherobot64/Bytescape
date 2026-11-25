import { useState, type KeyboardEvent } from 'react';
import { MAX_INTERESTS, normalizeCustomInterest } from '../utils/interests';

interface Props {
  /** Currently selected interest ids (used for dup + cap checks). */
  interests: string[];
  /** Called with the normalized text when it passes validation. */
  onAdd: (text: string) => void;
}

/**
 * Small "add your own interest" affordance: a toggle button opens an inline
 * input (Enter submits, Escape closes) with an aria live feedback line for
 * validation messages. Persisted ids are raw user text — `users.interests`
 * is text[] server-side, so no schema change is involved.
 */
export default function AddCustomInterest({ interests, onAdd }: Props) {
  const [open, setOpen] = useState(false);
  const [value, setValue] = useState('');
  const [msg, setMsg] = useState<{ text: string; ok: boolean } | null>(null);

  const submit = () => {
    const id = normalizeCustomInterest(value);
    if (!id) {
      setMsg({ text: 'Type an interest', ok: false });
      return;
    }
    if (interests.some((i) => i.toLowerCase() === id.toLowerCase())) {
      setMsg({ text: 'Already selected', ok: false });
      return;
    }
    if (interests.length >= MAX_INTERESTS) {
      setMsg({ text: 'Maximum reached', ok: false });
      return;
    }
    onAdd(id);
    setValue('');
    setMsg({ text: `Added "${id}"`, ok: true });
  };

  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      submit();
    } else if (e.key === 'Escape') {
      setOpen(false);
      setMsg(null);
    }
  };

  if (!open) {
    return (
      <div style={{ marginTop: 8 }}>
        <button
          type="button"
          className="btn btn-small"
          aria-expanded={false}
          onClick={() => {
            setOpen(true);
            setMsg(null);
          }}
        >
          + Custom interest
        </button>
      </div>
    );
  }

  return (
    <div style={{ marginTop: 8, display: 'flex', gap: 8, alignItems: 'center', flexWrap: 'wrap' }}>
      <input
        aria-label="Custom interest"
        value={value}
        placeholder="Type your own interest"
        onChange={(e) => {
          setValue(e.target.value);
          setMsg(null);
        }}
        onKeyDown={onKeyDown}
        style={{ flex: 1, minWidth: 160 }}
      />
      <button type="button" className="btn btn-small" onClick={submit}>
        Add
      </button>
      <button
        type="button"
        className="btn-link"
        onClick={() => {
          setOpen(false);
          setMsg(null);
        }}
      >
        Cancel
      </button>
      <span
        role={msg?.ok ? 'status' : 'alert'}
        style={{ fontSize: 12, color: msg?.ok ? 'var(--accent)' : 'var(--danger)' }}
      >
        {msg?.text ?? ''}
      </span>
    </div>
  );
}
