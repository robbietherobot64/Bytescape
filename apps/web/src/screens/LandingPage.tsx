import { useState } from 'react';
import { BrandMark } from '../components/brand/BrandArt';

// Public landing page for logged-out visitors. One page, three visual
// treatments for comparison: warm (recommended default), retro (the current
// terminal direction), and myspace (early-web self-expression). The copy is
// shared by all three so only the aesthetic changes.

interface Props {
  /** Enter the existing auth flow (signup with invite field / sign in). */
  onJoin: () => void;
}

const WIKI_HOME = 'https://bytescape.social/wiki/';
const FAQ_URL = 'https://bytescape.social/wiki/#/faq.md';
const REPO_URL = 'https://github.com/robbietherobot64/Bytescape';

const VARIANTS = [
  { id: 'warm', label: 'Warm' },
  { id: 'retro', label: 'Retro' },
  { id: 'myspace', label: 'MySpace' },
] as const;

type VariantId = (typeof VARIANTS)[number]['id'];

// The direction chosen from the landing comparison (2026-11-18). Version the
// storage key so a previous Warm/Retro preview choice does not mask the new
// default for returning testers.
const DEFAULT_VARIANT: VariantId = 'myspace';
const VARIANT_STORAGE_KEY = 'bytescape.landingVariant.v2';

function isVariant(value: string | null): value is VariantId {
  return value === 'warm' || value === 'retro' || value === 'myspace';
}

function initialVariant(): VariantId {
  try {
    const stored = window.localStorage.getItem(VARIANT_STORAGE_KEY);
    if (isVariant(stored)) return stored;
  } catch {
    // Storage unavailable — use the recommended default.
  }
  return DEFAULT_VARIANT;
}

const PROOF = [
  { value: '40M+', label: 'people on the network' },
  { value: 'Verified', label: 'Instagram archive import' },
  { value: 'Open source', label: 'self-hostable, AGPL-3.0' },
];

const FEATURES = [
  {
    number: '01',
    title: 'Bring your history',
    body: 'Import a Facebook, Instagram, or Threads archive. Posts, photos, videos, and the people you already know come with you.',
  },
  {
    number: '02',
    title: 'Find your people',
    body: 'We match your imported contacts against the network, so your friend graph comes back — with one-click follows.',
  },
  {
    number: '03',
    title: 'Make it yours',
    body: 'Drag-and-drop widgets, themes, music, galleries. Your profile should feel like your corner of the internet, not a template.',
  },
];

export default function LandingPage({ onJoin }: Props) {
  const [variant, setVariant] = useState<VariantId>(initialVariant);
  const host = window.location.hostname;
  const showSwitcher =
    host === 'test.bytescape.social' || host === 'localhost' || host === '127.0.0.1';

  const chooseVariant = (next: VariantId) => {
    setVariant(next);
    try {
      window.localStorage.setItem(VARIANT_STORAGE_KEY, next);
    } catch {
      // Persistence is optional.
    }
  };

  return (
    <div className={`lp lp-${variant}`} id="top" data-landing-variant={variant}>
      <div className="lp-shell">
        <header className="lp-nav">
          <a className="lp-brand" href="#top" aria-label="Bytescape home">
            <span className="lp-brand-mark" aria-hidden="true"><BrandMark size={16} mono /></span>
            <span>Bytescape</span>
          </a>
          <nav className="lp-nav-actions" aria-label="Account">
            <button type="button" className="lp-textbtn" onClick={onJoin}>
              Sign in
            </button>
            <button type="button" className="lp-btn lp-btn-small" onClick={onJoin}>
              Join
            </button>
          </nav>
        </header>

        <main>
          <section className="lp-hero">
            <div className="lp-hero-copy">
              <p className="lp-eyebrow">Open social for people leaving Facebook &amp; Instagram</p>
              <h1>
                Your history.
                <br />
                Your people.
                <br />
                <em>Your place.</em>
              </h1>
              <p className="lp-lede">
                Import your archive. Find the friends you already have. Build a profile and
                feed that feel like yours — on an open network, with no ads and no engagement
                algorithm.
              </p>
              <div className="lp-actions">
                <button type="button" className="lp-btn lp-btn-primary" onClick={onJoin}>
                  Join with an invite <span aria-hidden="true">→</span>
                </button>
                <a className="lp-btn lp-btn-ghost" href={WIKI_HOME}>
                  How it works
                </a>
              </div>
              <p className="lp-fine">Invite-gated for now · Bluesky + fediverse sign-in · Free</p>
            </div>

            <div className="lp-visual">
              <div
                className="lp-window"
                role="img"
                aria-label="Illustrative preview of a Bytescape profile and chronological feed"
              >
                <div className="lp-window-bar">
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-window-url">bytescape.social / maya</span>
                  <span className="lp-window-tag">preview</span>
                </div>
                <div className="lp-window-body">
                  <aside className="lp-rail" aria-hidden="true">
                    <span className="lp-rail-item lp-rail-active">Feed</span>
                    <span className="lp-rail-item">Messages</span>
                    <span className="lp-rail-item">Vault</span>
                    <span className="lp-rail-item">Profile</span>
                  </aside>
                  <div className="lp-mini">
                    <div className="lp-mini-profile">
                      <span className="lp-avatar">M</span>
                      <div className="lp-mini-id">
                        <strong>Maya</strong>
                        <span>@maya · joined from Instagram</span>
                      </div>
                      <span className="lp-mini-stats">128 posts · 64 friends</span>
                    </div>
                    <article className="lp-mini-post">
                      <span className="lp-mini-badge">📦 Instagram archive</span>
                      <p>“Brought 11 years of photos with me. My 2014 self is thriving.”</p>
                      <div className="lp-mini-actions" aria-hidden="true">
                        <span>♥ 12</span>
                        <span>💬 3</span>
                        <span>↗ share</span>
                      </div>
                    </article>
                    <article className="lp-mini-post">
                      <p>Found three old friends in the first ten minutes.</p>
                      <div className="lp-mini-actions" aria-hidden="true">
                        <span>♥ 8</span>
                        <span>💬 2</span>
                        <span>↗ share</span>
                      </div>
                    </article>
                    {variant === 'myspace' && (
                      <div className="lp-mini-top8" aria-hidden="true">
                        <span className="lp-mini-top8-label">Top 8</span>
                        <span className="lp-mini-top8-faces">
                          <span>A</span><span>J</span><span>R</span><span>S</span>
                          <span>K</span><span>L</span><span>N</span><span>T</span>
                        </span>
                      </div>
                    )}
                  </div>
                </div>
              </div>
            </div>
          </section>

          <section className="lp-proof" aria-label="Why Bytescape">
            {PROOF.map((item) => (
              <div key={item.value} className="lp-proof-item">
                <strong>{item.value}</strong>
                <span>{item.label}</span>
              </div>
            ))}
          </section>

          <section className="lp-features" aria-labelledby="lp-features-title">
            <div className="lp-section-head">
              <p className="lp-kicker">The point</p>
              <h2 id="lp-features-title">A social network that gives things back.</h2>
            </div>
            <div className="lp-feature-grid">
              {FEATURES.map((feature) => (
                <article key={feature.number} className="lp-feature">
                  <span className="lp-feature-number">{feature.number}</span>
                  <h3>{feature.title}</h3>
                  <p>{feature.body}</p>
                </article>
              ))}
            </div>
          </section>

          <section className="lp-cta" aria-labelledby="lp-cta-title">
            <div>
              <p className="lp-kicker">Move in</p>
              <h2 id="lp-cta-title">Your corner of the internet is waiting.</h2>
              <p>
                Bytescape is invite-gated while it grows. Bring your history, find your
                people, and help build a better social network.
              </p>
            </div>
            <div className="lp-actions">
              <button type="button" className="lp-btn lp-btn-primary" onClick={onJoin}>
                Join with an invite
              </button>
              <a className="lp-btn lp-btn-ghost" href={FAQ_URL}>
                Read the FAQ
              </a>
            </div>
          </section>
        </main>

        <footer className="lp-footer">
          <span>Bytescape · Open social on the open web</span>
          <nav aria-label="Project links">
            <a href={WIKI_HOME}>Wiki</a>
            <a href={REPO_URL}>GitHub</a>
            <a href={FAQ_URL}>FAQ</a>
          </nav>
        </footer>
      </div>

      {showSwitcher && (
        <div className="lp-preview" role="group" aria-label="Landing style preview">
          <span className="lp-preview-label">Style preview</span>
          {VARIANTS.map((option) => (
            <button
              key={option.id}
              type="button"
              aria-pressed={variant === option.id}
              onClick={() => chooseVariant(option.id)}
            >
              {option.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
