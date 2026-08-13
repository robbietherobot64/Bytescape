import { useEffect, useState } from "react";

/**
 * TerminalBoot — brand boot animation shown once after auth
 * (spec: onboarding-login.md §2.3, carried from v1 TerminalBoot.tsx).
 *
 * v2-corrected copy: `did:web` identity, AT Protocol network only — no
 * `did:key`, no ActivityPub/P2P references (AD-00). Returning users never
 * see this: SessionBootstrap routes valid sessions straight to the app.
 *
 * Lines type out sequentially; `onDone` fires after the final line so the
 * host can navigate to the app shell.
 */
const BOOT_LINES = [
  "> Booting bytescape kernel…",
  "> Connecting to AT Protocol network…",
  "> Resolving DID identity… [OK]",
  "> Loading feed subscriptions… [OK]",
  "> Profile loaded. Welcome to bytescape.",
];

export function TerminalBoot({ onDone }: { onDone?: () => void }) {
  const [lineCount, setLineCount] = useState(0);
  const [visibleChars, setVisibleChars] = useState(0);

  useEffect(() => {
    if (lineCount >= BOOT_LINES.length) {
      const t = setTimeout(() => onDone?.(), 400);
      return () => clearTimeout(t);
    }
    const line = BOOT_LINES[lineCount]!;
    if (visibleChars < line.length) {
      const t = setTimeout(() => setVisibleChars((v) => v + 1), 14);
      return () => clearTimeout(t);
    }
    // Line finished — pause, then advance to the next line.
    const t = setTimeout(() => {
      setLineCount((c) => c + 1);
      setVisibleChars(0);
    }, 120);
    return () => clearTimeout(t);
  }, [lineCount, visibleChars, onDone]);

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        minHeight: "100vh",
        fontFamily: "'Share Tech Mono', monospace",
        background: "#1a1a2e",
        color: "#33ff33",
        padding: "2rem",
      }}
      role="status"
      aria-label="Booting bytescape"
    >
      <div style={{ maxWidth: "420px", width: "100%" }}>
        <h1
          style={{
            fontFamily: "'VT323', monospace",
            fontSize: "2rem",
            marginBottom: "1.5rem",
            letterSpacing: "0.15em",
          }}
        >
          &gt; BYTESCAPE
        </h1>
        <div style={{ minHeight: "110px", textAlign: "left", fontSize: "0.9rem", lineHeight: 1.7 }}>
          {BOOT_LINES.slice(0, lineCount).map((line, i) => (
            <div key={i} style={{ whiteSpace: "pre-wrap" }}>
              {i === lineCount - 1 && lineCount < BOOT_LINES.length ? line.slice(0, visibleChars) : line}
              {i === lineCount - 1 && lineCount < BOOT_LINES.length && (
                <span style={{ animation: "terminal-blink 1s step-end infinite" }}>▊</span>
              )}
            </div>
          ))}
        </div>
        <style>{`@keyframes terminal-blink { 50% { opacity: 0; } }`}</style>
      </div>
    </div>
  );
}
