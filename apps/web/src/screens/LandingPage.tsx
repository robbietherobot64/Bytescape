import { useEffect } from 'react';
import { BrandMark } from '../components/brand/BrandArt';
import feedShot from '../assets/landing/Feed.png';
import groupsShot from '../assets/landing/Groups.png';
import storiesShot from '../assets/landing/Stories.png';
import customizeShot from '../assets/landing/Customization.png';
import './landing.css';

// Public landing page for logged-out visitors — a GeoCities-style personal
// page wearing the app's Retrofuturistic theme (amber phosphor on a near-
// black console, green chrome, CRT scanlines, chunky instrument-panel
// borders). One direction, no variant switcher: the copy explains exactly
// what Bytescape is and the screenshots show the real product.

interface Props {
  /** Enter the existing auth flow (signup with invite field / sign in). */
  onJoin: () => void;
}

const WIKI_HOME = 'https://bytescape.social/wiki/';
const FAQ_URL = 'https://bytescape.social/wiki/#/faq.md';
const REPO_URL = 'https://github.com/robbietherobot64/Bytescape';

// Honest stats only — every value here is about Bytescape itself, verified
// against APP_THEMES in utils/api.ts and the landing copy below.
const STATS = [
  { value: '3 networks', label: 'Bluesky + Mastodon + Lemmy/PieFed, one wall' },
  { value: '6 themes', label: 'Default, 1999, XP, Retrofuturistic, Light, Dark' },
  { value: 'AGPL-3.0', label: 'open source — read the code, host it yourself' },
];

const SHOTS = [
  {
    src: feedShot,
    id: 'shot-feed',
    className: 'lp-shot-wide',
    caption: (
      <>
        <strong>The wall:</strong> one chronological feed. The <em>Mushroom</em> post is from
        Bluesky, the one under it from Mastodon — no protocol badges needed to tell them
        apart, and no ranking tricks deciding what you see. Story circles on top, your
        hashtag and feed sources on the right.
      </>
    ),
  },
  {
    src: groupsShot,
    id: 'shot-groups',
    className: 'lp-shot-tall',
    caption: (
      <>
        <strong>Groups:</strong> Lemmy and PieFed communities (c/linux, c/nature) in the same
        app as your microblogging. Posts keep their hearts, upvotes and reply counts.
      </>
    ),
  },
  {
    src: storiesShot,
    id: 'shot-stories',
    className: 'lp-shot-mobile',
    caption: (
      <>
        <strong>Stories, on your phone:</strong> vertical, full-screen, Mastodon post included.
        The web app works at phone width — no app store required.
      </>
    ),
  },
  {
    src: customizeShot,
    id: 'shot-themes',
    className: 'lp-shot-tall',
    caption: (
      <>
        <strong>Themes:</strong> six presets — Default, 1999, XP, Retrofuturistic, Light, Dark —
        plus per-color overrides you can tweak yourself. This landing page is wearing
        Retrofuturistic.
      </>
    ),
  },
];

const FEATURES = [
  {
    number: '01',
    title: 'One wall, three networks',
    body: 'Your Bluesky follow graph, your Mastodon timeline, and Lemmy/PieFed group posts arrive in a single chronological feed. Source labels tell you where each post came from.',
  },
  {
    number: '02',
    title: 'Post back to your own accounts',
    body: 'Write once in Bytescape; it publishes to the Bluesky and Mastodon accounts you connected. Nobody migrates or mirrors you — posting goes to your real profiles.',
  },
  {
    number: '03',
    title: 'More than a timeline',
    body: 'Events, classifieds, stories, and a map view of what is happening where. Follows, replies, hashtags and DMs all work against the protocols themselves.',
  },
  {
    number: '04',
    title: 'Your profile, your rules',
    body: 'A MySpace-style widget grid you can drag around: photos, music, interests, feeds. Six built-in themes, per-widget colors, and custom CSS if you want to go further.',
  },
  {
    number: '05',
    title: 'Several accounts, one login',
    body: 'Switch between your connected accounts from the corner of the screen instead of juggling browser profiles and tabs.',
  },
  {
    number: '06',
    title: 'Bring your old posts',
    body: 'Import a Facebook, Instagram, or Threads GDPR archive — photos, videos and posts land in your Bytescape vault.',
  },
];

export default function LandingPage({ onJoin }: Props) {
  // The landing renders outside the app chrome, so give the document the
  // retrofuturistic palette for the scrollbar and overscroll areas.
  useEffect(() => {
    const previous = document.documentElement.style.backgroundColor;
    document.documentElement.style.backgroundColor = '#0d0f12';
    return () => {
      document.documentElement.style.backgroundColor = previous;
    };
  }, []);

  return (
    <div className="lp" id="top">
      <div className="lp-shell">
        <p className="lp-marquee" aria-hidden="true">
          <span>
            ★ welcome to bytescape.social ★ one wall for bluesky + mastodon + lemmy &amp; piefed
            ★ themes! stories! a map! ★ view source, it&apos;s agpl-3.0 ★ no ads, no algorithm,
            no venture capital ★ best viewed with your brain turned on ★
          </span>
        </p>

        <header className="lp-nav">
          <a className="lp-brand" href="#top" aria-label="Bytescape home">
            <span className="lp-brand-mark" aria-hidden="true"><BrandMark size={16} mono /></span>
            <span>bytescape</span>
            <span className="lp-cursor" aria-hidden="true">_</span>
          </a>
          <nav className="lp-nav-actions" aria-label="Account">
            <button type="button" className="lp-textbtn" onClick={onJoin}>
              sign in
            </button>
            <button type="button" className="lp-btn lp-btn-small" onClick={onJoin}>
              [ join ]
            </button>
          </nav>
        </header>

        <main>
          <section className="lp-hero">
            <div className="lp-hero-copy">
              <p className="lp-eyebrow">▓▒░ bytescape // your corner of the open social web ░▒▓</p>
              <h1>
                one wall
                <br />
                for all your
                <br />
                <em>social networks.</em>
              </h1>
              <p className="lp-lede">
                Bytescape is a dual-protocol social hub. Connect your Bluesky and Mastodon
                accounts and their posts land in one chronological wall — alongside groups from
                Lemmy and PieFed. You read everything in one place, and you post back to your
                real Bluesky and Mastodon accounts from here.
              </p>
              <div className="lp-actions">
                <button type="button" className="lp-btn lp-btn-primary" onClick={onJoin}>
                  &gt; join with an invite_
                </button>
                <a className="lp-btn lp-btn-ghost" href={WIKI_HOME}>
                  how it works
                </a>
              </div>
              <p className="lp-fine">
                invite-gated for now · sign in with Bluesky or Mastodon · free · no ads, no
                algorithm — just reverse-chronological
              </p>
            </div>

            <div className="lp-visual">
              <div
                className="lp-window"
                role="img"
                aria-label="Screenshot of the Bytescape feed showing a Bluesky photo post and a Mastodon post in one timeline"
              >
                <div className="lp-window-bar">
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-window-url">bytescape.social/feed — the wall</span>
                  <span className="lp-window-tag">real screenshot</span>
                </div>
                <div className="lp-window-body">
                  <img src={feedShot} alt="" />
                </div>
              </div>
              <div className="lp-hero-note" aria-hidden="true">
                ← actual bytescape, actual pixels
              </div>
            </div>
          </section>

          <section className="lp-stats" aria-label="Bytescape facts">
            {STATS.map((item) => (
              <div key={item.value} className="lp-stats-item">
                <strong>{item.value}</strong>
                <span>{item.label}</span>
              </div>
            ))}
          </section>

          <section className="lp-features" aria-labelledby="lp-features-title">
            <div className="lp-section-head">
              <p className="lp-kicker">what this thing actually does</p>
              <h2 id="lp-features-title">no buzzwords. here is the whole product:</h2>
            </div>
            <div className="lp-feature-grid">
              {FEATURES.map((feature) => (
                <article key={feature.number} className="lp-feature">
                  <span className="lp-feature-number">[ {feature.number} ]</span>
                  <h3>{feature.title}</h3>
                  <p>{feature.body}</p>
                </article>
              ))}
            </div>
          </section>

          <section className="lp-shots" aria-labelledby="lp-shots-title">
            <div className="lp-section-head">
              <p className="lp-kicker">proof, not promises</p>
              <h2 id="lp-shots-title">screenshots of the actual app</h2>
              <p className="lp-section-sub">
                Not mockups. These are bytescape running, taken from our QA capture set.
              </p>
            </div>
            <div className="lp-shot-grid">
              {SHOTS.map((shot) => (
                <figure key={shot.id} className={`lp-shot ${shot.className}`}>
                  <div className="lp-shot-frame">
                    <img src={shot.src} alt="" loading="lazy" />
                  </div>
                  <figcaption className="lp-shot-cap">
                    <span className="lp-shot-tag">screenshot.jpg</span>
                    {shot.caption}
                  </figcaption>
                </figure>
              ))}
            </div>
          </section>

          <section className="lp-guestbook" aria-label="Guestbook">
            <div className="lp-guestbook-inner">
              <p className="lp-guestbook-title">◆ welcome, traveler ◆</p>
              <p className="lp-guestbook-text">
                (this page ships no tracking scripts — no cookies, no analytics, nothing
                counting you. the code underneath is real though:{' '}
                <a href={REPO_URL}>github.com/robbietherobot64/Bytescape</a> runs this site,
                AGPL-3.0 — read it, fork it, host it.)
              </p>
            </div>
          </section>

          <section className="lp-cta" aria-labelledby="lp-cta-title">
            <div>
              <p className="lp-kicker">move in</p>
              <h2 id="lp-cta-title">your corner of the internet is waiting.</h2>
              <p>
                Bytescape is invite-gated while it grows. Connect your accounts, bring your
                old posts, and help build a social network that gives things back.
              </p>
            </div>
            <div className="lp-actions">
              <button type="button" className="lp-btn lp-btn-primary" onClick={onJoin}>
                &gt; join with an invite_
              </button>
              <a className="lp-btn lp-btn-ghost" href={FAQ_URL}>
                read the faq
              </a>
            </div>
          </section>
        </main>

        <footer className="lp-footer">
          <span>
            bytescape — © 2026 · made by hand on the open web · <a href="#top">top ↑</a>
          </span>
          <nav aria-label="Project links">
            <a href={WIKI_HOME}>wiki</a>
            <a href={REPO_URL}>github</a>
            <a href={FAQ_URL}>faq</a>
          </nav>
        </footer>
      </div>
    </div>
  );
}
