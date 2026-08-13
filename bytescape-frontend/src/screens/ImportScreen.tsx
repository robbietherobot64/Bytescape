/**
 * ImportScreen — Facebook/Instagram/Threads archive import (spec: Import).
 *
 * Four stages: platform select → upload (drag-and-drop) → processing (SSE
 * progress stream) → done (summary + CTAs). Per spec 4.4, progress streams
 * via SSE (not polling); per-item errors surface in a collapsible list.
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  uploadArchive,
  subscribeImportProgress,
  fetchImportSessions,
  type ImportProgressEvent,
  type ImportSession,
} from "../lib/import-api";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";

type Stage = "idle" | "uploading" | "processing" | "done" | "error";

const PLATFORMS = [
  { id: "facebook", label: "Facebook", icon: "📘" },
  { id: "instagram", label: "Instagram", icon: "📸" },
  { id: "threads", label: "Threads", icon: "🧵" },
];

interface ItemError {
  key: string;
  message: string;
}

export function ImportScreen({ userHandle }: { userHandle?: string }) {
  const navigate = useNavigate();
  const [platform, setPlatform] = useState("facebook");
  const [stage, setStage] = useState<Stage>("idle");
  const [dragOver, setDragOver] = useState(false);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [progress, setProgress] = useState<ImportProgressEvent | null>(null);
  const [itemErrors, setItemErrors] = useState<ItemError[]>([]);
  const [errorsOpen, setErrorsOpen] = useState(false);
  const [reconnecting, setReconnecting] = useState(false);
  const [pastSessions, setPastSessions] = useState<ImportSession[]>([]);
  const fileInputRef = useRef<HTMLInputElement>(null);

  // Load prior sessions for the empty state.
  useEffect(() => {
    fetchImportSessions()
      .then(setPastSessions)
      .catch(() => {});
  }, []);

  const startUpload = useCallback(
    async (file: File) => {
      if (!file.name.toLowerCase().endsWith(".zip")) {
        setUploadError("Please choose a .zip archive.");
        return;
      }
      setStage("uploading");
      setUploadError(null);
      setItemErrors([]);
      try {
        const res = await uploadArchive(file, platform);
        setSessionId(res.session_id);
        setProgress({
          session_id: res.session_id,
          kind: "progress",
          imported: 0,
          total: 0,
          skipped: 0,
          media: 0,
          contacts: 0,
          error_count: 0,
        });
        setStage("processing");
      } catch (e) {
        setUploadError((e as Error).message || "Upload failed. Please try again.");
        setStage("error");
      }
    },
    [platform],
  );

  // Subscribe to SSE progress once processing begins.
  useEffect(() => {
    if (stage !== "processing" || !sessionId) return;
    const close = subscribeImportProgress(sessionId, {
      onProgress: (e) => {
        setProgress(e);
        setReconnecting(false);
      },
      onItemError: (e) => {
        setItemErrors((prev) => [...prev, { key: e.item_key ?? "item", message: e.message ?? "error" }]);
      },
      onComplete: (e) => {
        setProgress(e);
        setStage("done");
      },
      onFailed: (e) => {
        setUploadError(e.message ?? "Import failed — no items could be processed.");
        setStage("error");
      },
      onConnectionError: () => setReconnecting(true),
    });
    return close;
  }, [stage, sessionId]);

  const onDrop = useCallback(
    (e: React.DragEvent) => {
      e.preventDefault();
      setDragOver(false);
      const file = e.dataTransfer.files?.[0];
      if (file) startUpload(file);
    },
    [startUpload],
  );

  const onPick = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (file) startUpload(file);
    e.target.value = "";
  };



  return (
    <div className="import-screen">
      <TabBar activeTab="" onTabChange={() => {}} userHandle={userHandle} />
      <div className="import-shell">
        <header className="import-header">
          <h1>Import your archive</h1>
          <p>Upload your GDPR export to bring your posts into the vault.</p>
        </header>

        {/* Step 1: platform */}
        <section className="import-section">
          <h2>Step 1 · Choose platform</h2>
          <div className="import-platforms">
            {PLATFORMS.map((p) => (
              <button
                key={p.id}
                className={`import-platform${platform === p.id ? " selected" : ""}`}
                disabled={stage === "uploading" || stage === "processing"}
                onClick={() => setPlatform(p.id)}
              >
                <span className="import-platform-icon">{p.icon}</span>
                {p.label}
              </button>
            ))}
          </div>
          {platform !== "facebook" && (
            <p className="import-note">Instagram and Threads archives are supported — upload your GDPR export ZIP to get started.</p>
          )}
        </section>

        <section className="import-section">
          <h2>Step 2 · Upload archive</h2>
          <div
            className={`import-dropzone${dragOver ? " drag-over" : ""}${stage === "uploading" ? " uploading" : ""}`}
            onDragOver={(e) => {
              e.preventDefault();
              setDragOver(true);
            }}
            onDragLeave={() => setDragOver(false)}
            onDrop={onDrop}
            onClick={() => fileInputRef.current?.click()}
            role="button"
            tabIndex={0}
          >
            <div className="import-dropzone-icon">📦</div>
            {stage === "uploading" ? (
              <p>Uploading…</p>
            ) : (
              <>
                <p>Drop your {PLATFORMS.find((p) => p.id === platform)?.label} export ZIP here</p>
                <p className="import-dropzone-sub">or <span className="import-link">choose a file…</span> (max 2 GB)</p>
              </>
            )}
            <input ref={fileInputRef} type="file" accept=".zip,application/zip" hidden onChange={onPick} />
          </div>
          {uploadError && <p className="import-error-text">⚠ {uploadError}</p>}
        </section>

        {/* Step 3: processing */}
        {stage === "processing" && progress && (
          <section className="import-section">
            <h2>
              Step 3 · Processing
              {reconnecting && <span className="import-reconnect"> · Reconnecting…</span>}
            </h2>
            <div className="import-progress">
              <ProgressBar label="Posts" current={progress.imported + progress.skipped} total={progress.total} />
              <ProgressBar label="Media" current={progress.media} total={progress.media > 0 ? progress.media : 0} />
              {progress.contacts > 0 && (
                <ProgressBar label="Contacts" current={progress.contacts} total={progress.contacts} />
              )}
              {progress.skipped > 0 && (
                <p className="import-progress-skipped">Skipped (duplicate): {progress.skipped}</p>
              )}
              {itemErrors.length > 0 && (
                <div className="import-errors">
                  <button className="import-errors-toggle" onClick={() => setErrorsOpen((v) => !v)}>
                    ⚠ {itemErrors.length} item{itemErrors.length === 1 ? "" : "s"} with errors {errorsOpen ? "▲" : "▼"}
                  </button>
                  {errorsOpen && (
                    <ul className="import-errors-list">
                      {itemErrors.map((err, i) => (
                        <li key={`${err.key}-${i}`}>
                          <span className="import-error-key">{err.key}</span> {err.message}
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              )}
            </div>
          </section>
        )}

        {/* Step 4: done */}
        {stage === "done" && progress && (
          <section className="import-section import-done">
            <h2>✅ Import complete!</h2>
            <p className="import-done-stats">
              {progress.imported} posts · {progress.media} media
              {progress.contacts > 0 ? ` · ${progress.contacts} contacts` : ""}
              {progress.skipped > 0 ? ` · ${progress.skipped} skipped (duplicate)` : ""}
              {progress.error_count > 0 ? ` · ${progress.error_count} errors` : ""}
            </p>
            <div className="import-done-actions">
              <button className="import-cta primary" onClick={() => navigate("/friends/discover")}>
                Find Friends
              </button>
              <button className="import-cta" onClick={() => navigate("/vault")}>
                View Vault
              </button>
              <button className="import-cta" onClick={() => navigate("/")}>
                Go to Feed
              </button>
            </div>
          </section>
        )}

        {/* Past sessions */}
        {stage === "idle" && pastSessions.length > 0 && (
          <section className="import-section">
            <h2>Recent imports</h2>
            <ul className="import-sessions">
              {pastSessions.slice(0, 5).map((s) => (
                <li key={s.id} className="import-session">
                  <span className="import-session-source">{s.source}</span>
                  <span className={`import-session-status ${s.status}`}>{s.status}</span>
                  <span className="import-session-stats">
                    {s.imported_posts}/{s.total_posts} posts
                    {s.contacts_count > 0 ? ` · ${s.contacts_count} contacts` : ""}
                  </span>
                </li>
              ))}
            </ul>
            <button className="import-cta" onClick={() => navigate("/vault")}>
              View Vault
            </button>
          </section>
        )}
      </div>
      <MobileNav />
    </div>
  );
}

function ProgressBar({ label, current, total }: { label: string; current: number; total: number }) {
  const pct = total > 0 ? Math.min(100, Math.round((current / total) * 100)) : 0;
  return (
    <div className="import-progress-bar">
      <div className="import-progress-bar-head">
        <span>{label}</span>
        <span>
          {current} / {total || "…"}
        </span>
      </div>
      <div className="import-progress-bar-track">
        <div className="import-progress-bar-fill" style={{ width: `${pct}%` }} />
      </div>
    </div>
  );
}
