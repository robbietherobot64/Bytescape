import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { register, verifyEmail, storeTokens } from "../lib/api";

type Stage = "form" | "verify";

/**
 * Native signup — invite-gated (FR-30, §9).
 *
 * Fields: invite code, email, handle, password (×2), CAPTCHA token (dev-only).
 * On submit → `pending` state → "check your inbox" verification step → session.
 */
export function Signup() {
  const navigate = useNavigate();
  const [stage, setStage] = useState<Stage>("form");
  const [inviteCode, setInviteCode] = useState("");
  const [email, setEmail] = useState("");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [passwordAgain, setPasswordAgain] = useState("");
  const [captchaToken, setCaptchaToken] = useState("");
  const [devCode, setDevCode] = useState<string | null>(null);
  const [verifyCode, setVerifyCode] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);

  const fieldStyle: React.CSSProperties = {
    width: "100%",
    padding: "0.7rem 0.9rem",
    marginBottom: "0.9rem",
    background: "#12122a",
    border: "1px solid #33ff3355",
    borderRadius: "4px",
    color: "#33ff33",
    fontFamily: "'Share Tech Mono', monospace",
    fontSize: "1rem",
    boxSizing: "border-box",
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setInfo(null);

    if (password !== passwordAgain) {
      setError("passwords don't match");
      return;
    }

    setLoading(true);
    try {
      const resp = await register({
        username,
        email,
        password,
        invite_code: inviteCode.trim() || undefined,
        captcha_token: captchaToken.trim() || undefined,
      });
      setDevCode(resp.dev_code ?? null);
      setStage("verify");
      setInfo("account created — check your inbox for a 6-digit code");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create account");
    } finally {
      setLoading(false);
    }
  };

  const handleVerify = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading(true);
    try {
      const resp = await verifyEmail(email, verifyCode);
      storeTokens(resp.access_token, resp.refresh_token, resp.user.user_type);
      navigate(`/@${resp.user.username}`, { replace: true });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Verification failed");
    } finally {
      setLoading(false);
    }
  };

  if (stage === "verify") {
    return (
      <div style={pageStyle}>
        <div style={{ maxWidth: "420px", width: "100%", textAlign: "center" }}>
          <h1 style={titleStyle}>&gt; verify your email</h1>
          <p style={{ opacity: 0.6, marginBottom: "1.5rem", fontSize: "0.9rem" }}>
            a 6-digit code was sent to <strong>{email}</strong>
          </p>
          {devCode && (
            <div style={noticeStyle}>
              dev mode (SMTP disabled) — your code is <strong>{devCode}</strong>
            </div>
          )}
          {info && <div style={noticeStyle}>{info}</div>}
          {error && <div style={errorStyle}>⚠ {error}</div>}
          <form onSubmit={handleVerify}>
            <input
              value={verifyCode}
              onChange={(e) => setVerifyCode(e.target.value)}
              placeholder="000000"
              maxLength={6}
              inputMode="numeric"
              style={{ ...fieldStyle, textAlign: "center", letterSpacing: "0.4em", fontSize: "1.4rem" }}
            />
            <button type="submit" disabled={loading || verifyCode.length !== 6} style={buttonStyle}>
              {loading ? "&gt; VERIFYING..." : "&gt; verify & sign in"}
            </button>
          </form>
          <button onClick={() => setStage("form")} style={ghostButtonStyle}>
            ← back
          </button>
        </div>
      </div>
    );
  }

  return (
    <div style={pageStyle}>
      <div style={{ maxWidth: "420px", width: "100%", textAlign: "center" }}>
        <h1 style={titleStyle}>&gt; create your bytescape home</h1>
        <p style={{ opacity: 0.6, marginBottom: "2rem", fontSize: "0.9rem" }}>
          invite-gated during early access
        </p>

        {error && <div style={errorStyle}>⚠ {error}</div>}

        <form onSubmit={handleSubmit}>
          <input
            value={inviteCode}
            onChange={(e) => setInviteCode(e.target.value)}
            placeholder="invite code"
            autoCapitalize="off"
            autoCorrect="off"
            spellCheck={false}
            style={fieldStyle}
          />
          <input
            type="email"
            value={email}
            onChange={(e) => setEmail(e.target.value)}
            placeholder="email"
            autoCapitalize="off"
            autoCorrect="off"
            spellCheck={false}
            required
            style={fieldStyle}
          />
          <div style={{ display: "flex", gap: "0.5rem" }}>
            <input
              value={username}
              onChange={(e) => setUsername(e.target.value.toLowerCase())}
              placeholder="handle"
              autoCapitalize="off"
              autoCorrect="off"
              spellCheck={false}
              required
              style={{ ...fieldStyle, flex: 1 }}
            />
            <span style={{ alignSelf: "center", opacity: 0.4, fontSize: "0.85rem", whiteSpace: "nowrap" }}>
              .bytescape.social
            </span>
          </div>
          <input
            type="password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder="password (8+ chars)"
            required
            style={fieldStyle}
          />
          <input
            type="password"
            value={passwordAgain}
            onChange={(e) => setPasswordAgain(e.target.value)}
            placeholder="password again"
            required
            style={fieldStyle}
          />
          <input
            value={captchaToken}
            onChange={(e) => setCaptchaToken(e.target.value)}
            placeholder="captcha token (optional in dev)"
            autoCapitalize="off"
            autoCorrect="off"
            spellCheck={false}
            style={fieldStyle}
          />
          <button type="submit" disabled={loading} style={buttonStyle}>
            {loading ? "&gt; CREATING..." : "&gt; create account"}
          </button>
        </form>

        <button onClick={() => navigate("/login")} style={ghostButtonStyle}>
          ← back to sign in
        </button>
      </div>
    </div>
  );
}

const pageStyle: React.CSSProperties = {
  display: "flex",
  flexDirection: "column",
  alignItems: "center",
  justifyContent: "center",
  minHeight: "100vh",
  fontFamily: "'Share Tech Mono', monospace",
  background: "#1a1a2e",
  color: "#33ff33",
  padding: "2rem",
};

const titleStyle: React.CSSProperties = {
  fontFamily: "'VT323', monospace",
  fontSize: "2rem",
  marginBottom: "0.25rem",
  letterSpacing: "0.1em",
};

const buttonStyle: React.CSSProperties = {
  width: "100%",
  padding: "0.9rem 1.5rem",
  marginBottom: "1rem",
  background: "#33ff3318",
  border: "1px solid #33ff33",
  borderRadius: "4px",
  color: "#33ff33",
  fontFamily: "'Share Tech Mono', monospace",
  fontSize: "1rem",
  cursor: "pointer",
};

const ghostButtonStyle: React.CSSProperties = {
  background: "transparent",
  border: "none",
  color: "#33ff33aa",
  fontFamily: "'Share Tech Mono', monospace",
  fontSize: "0.85rem",
  cursor: "pointer",
  marginTop: "0.5rem",
};

const errorStyle: React.CSSProperties = {
  background: "#2a1a1a",
  border: "1px solid #ff3333",
  borderRadius: "4px",
  padding: "0.75rem",
  marginBottom: "1.5rem",
  color: "#ff6666",
  textAlign: "left",
  fontSize: "0.85rem",
};

const noticeStyle: React.CSSProperties = {
  background: "#12202a",
  border: "1px solid #33ff3360",
  borderRadius: "4px",
  padding: "0.75rem",
  marginBottom: "1.5rem",
  color: "#66ff99",
  textAlign: "left",
  fontSize: "0.85rem",
};
