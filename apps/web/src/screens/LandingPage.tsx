import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { BrandMark, ModuleIcon } from '../components/brand/BrandArt';
import feedShot from '../assets/landing/Feed.png';
import groupsShot from '../assets/landing/Groups.png';
import storiesShot from '../assets/landing/Stories.png';
import customizeShot from '../assets/landing/Customization.png';
import { INTEREST_CATEGORIES } from '../utils/interests';
import { useDocumentTitle } from '../utils/useDocumentTitle';
import './landing.css';

// Public landing page for logged-out visitors — a GeoCities-style personal
// page wearing the app's Retrofuturistic theme (amber phosphor on a near-
// black console, green chrome, CRT scanlines, chunky instrument-panel
// borders). The copy explains exactly what Bytescape is and the screenshots
// show the real product.
//
// Owner skin comparison (2026-11-25): ?theme=xp and ?theme=myspace swap
// decorative skins over the SAME layout; retrofuturistic stays the default
// and is byte-identical when the param is missing or unknown.
//
// Grounding: every product claim traces to the wiki or a shipped feature.
// The interest chips below are sliced from INTEREST_CATEGORIES in
// utils/interests.ts — the same catalog the in-app picker renders, so the
// page stays honest if the catalog changes.

interface Props {
  /** Enter the existing auth flow (signup with invite field / sign in). */
  onJoin: () => void;
}

const WIKI_HOME = 'https://bytescape.social/wiki/';
const FAQ_URL = 'https://bytescape.social/wiki/#/faq.md';
const REPO_URL = 'https://github.com/robbietherobot64/Bytescape';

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
    className: '',
    caption: (
      <>
        <strong>Groups:</strong> Lemmy and PieFed communities (c/linux, c/nature) in the same
        app as your microblogging. Posts keep their hearts, upvotes and reply counts.
      </>
    ),
  },
  {
    src: customizeShot,
    id: 'shot-themes',
    className: '',
    caption: (
      <>
        <strong>Themes:</strong> six presets — Default, 1999, XP, Retrofuturistic, Light, Dark —
        plus per-color overrides you can tweak yourself. This landing page is wearing
        Retrofuturistic.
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
];

// Upload → vault → match → follow → feed. Wording mirrors the shipped
// import flow (wiki design/import.md) and the status page's shipped demo
// step: "imported contacts matched against the network: one-click follow".
const FLOW_STEPS = [
  {
    icon: 'Import',
    title: 'Upload your archive',
    body: 'Facebook, Instagram, Threads, Mastodon export - we walk you through the process',
  },
  {
    icon: 'Vault',
    title: 'Everything lands in your vault',
    body: 'Posts, photos and videos become living content again.',
  },
  {
    icon: 'Profile',
    title: 'Your contacts are matched',
    body: 'Imported contacts matched against the network: one-click follow.',
  },
  {
    icon: 'Feed',
    title: 'Your feed fills with real people',
    body: 'Old friends, live again — and when new ones arrive, you’ll know.',
  },
];

const FEATURES = [
  {
    icon: 'Import',
    title: 'Escape the walled gardens',
    body: 'Facebook, Instagram, Threads GDPR archives in; your photos, posts and videos become living content again.',
  },
  {
    icon: 'Feed',
    title: 'One feed, every network?',
    body: 'Bluesky, Mastodon and Lemmy/PieFed groups in one chronological feed — and what you post here publishes back to your real accounts.',
  },
  {
    icon: 'Groups',
    title: 'Groups without a new home',
    body: 'Lemmy and PieFed communities in the same app as your microblogging. Hearts, upvotes and replies intact.',
  },
  {
    icon: 'Exchange',
    title: 'Events, classifieds & a map',
    body: "Find what's on near you; classifieds live in beta with a real map view.",
  },
  {
    icon: 'Settings',
    title: 'Your profile, your rules',
    body: 'Drag-and-drop widget grid, six preset themes, custom CSS.',
  },
  {
    icon: 'Account',
    title: 'Many accounts, one login',
    body: 'Switch between your connected Bluesky and Mastodon accounts from one corner.',
  },
];

type Skin = 'xp' | 'myspace' | null;

// Skins are read once per render from the URL; no param (or an unknown
// one) means the default retrofuturistic landing, unchanged.
function readLandingSkin(): Skin {
  const param = new URLSearchParams(window.location.search).get('theme');
  return param === 'xp' || param === 'myspace' ? param : null;
}

// In-page skin switch: rewrite ?theme= without a reload. Other query params
// (e.g. ?join) are preserved; reset drops only theme.
function selectSkin(next: Skin): void {
  const params = new URLSearchParams(window.location.search);
  if (next) params.set('theme', next);
  else params.delete('theme');
  const query = params.toString();
  window.history.replaceState({}, '', query ? `/?${query}` : '/');
  window.dispatchEvent(new PopStateEvent('popstate'));
}

// Decorative MySpace-profile nod: a Top-8 widget. Names are networks and
// friendly placeholders, not a real ranking or product claim.
const TOP8 = [
  'bytescape',
  'bluesky',
  'mastodon',
  'lemmy + piefed',
  'your archive',
  'old friends',
  'new people',
  'you :)',
];

export default function LandingPage({ onJoin }: Props) {
  const [skin, setSkin] = useState<Skin>(readLandingSkin);
  const introRef = useRef<HTMLElement>(null);
  useDocumentTitle('Bytescape');

  // The in-page skin switch rewrites ?theme= and fires popstate; re-read the
  // skin so the layout swaps without a reload (App re-evaluates the gate too).
  useEffect(() => {
    const onPop = () => setSkin(readLandingSkin());
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  }, []);

  // The landing renders outside the app chrome, so give the document the
  // skin's palette for the scrollbar and overscroll areas, plus the skin
  // class on <html> so page-level scrollbar CSS can scope to it.
  useEffect(() => {
    const previous = document.documentElement.style.backgroundColor;
    const skinBg = skin === 'xp' ? '#245edc' : skin === 'myspace' ? '#ffd9f0' : '#0d0f12';
    document.documentElement.style.backgroundColor = skinBg;
    if (skin) document.documentElement.classList.add(`lp-skin-${skin}`);
    return () => {
      document.documentElement.style.backgroundColor = previous;
      if (skin) document.documentElement.classList.remove(`lp-skin-${skin}`);
    };
  }, [skin]);

  // MySpace skin: sparkle cursor trail. Decorative only; skipped for
  // reduced-motion users and torn down on unmount.
  useEffect(() => {
    if (skin !== 'myspace') return;
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    let lastX = -999;
    let lastY = -999;
    const onMove = (event: MouseEvent) => {
      const dx = event.clientX - lastX;
      const dy = event.clientY - lastY;
      if (dx * dx + dy * dy < 576) return; // >24px since last sparkle
      lastX = event.clientX;
      lastY = event.clientY;
      const sparkle = document.createElement('span');
      sparkle.className = 'lp-sparkle-trail';
      sparkle.textContent = Math.random() > 0.5 ? '✦' : '✧';
      sparkle.style.left = `${event.clientX}px`;
      sparkle.style.top = `${event.clientY}px`;
      sparkle.style.color = ['#ff00cc', '#ffcc00', '#cc66ff'][Math.floor(Math.random() * 3)];
      document.body.appendChild(sparkle);
      window.setTimeout(() => sparkle.remove(), 700);
    };
    window.addEventListener('mousemove', onMove);
    return () => window.removeEventListener('mousemove', onMove);
  }, [skin]);

  // Scroll-driven intro: a brick wall covers the hero and a hole opens to
  // reveal it as the user scrolls. Everything runs through CSS custom props
  // set per-frame; without JS or under reduced motion the wall never renders
  // and the hero shows immediately.
  useLayoutEffect(() => {
    const intro = introRef.current;
    const scroller = intro?.closest<HTMLElement>('.lp');
    const stage = intro?.querySelector<HTMLElement>('.lp-intro-stage');
    const hero = intro?.querySelector<HTMLElement>('.lp-hero');
    if (!intro || !scroller || !stage || !hero) return;
    const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
    let runwayPx = 0;
    let raf = 0;

    const applyFrame = (): void => {
      raf = 0;
      if (intro.dataset.introMode !== 'run') return;
      const rect = intro.getBoundingClientRect();
      const p = Math.min(1, Math.max(0, -rect.top / runwayPx));
      const maxR = Math.round(Math.hypot(scroller.clientWidth, scroller.clientHeight));
      intro.style.setProperty('--p', p.toFixed(4));
      intro.style.setProperty('--hole', `${Math.round(Math.pow(p, 0.75) * maxR)}px`);
      intro.style.setProperty('--hole-y', `${Math.round(scroller.clientHeight * 0.45 - rect.top)}px`);
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(applyFrame);
    };
    const setMode = (on: boolean): void => {
      if (on) {
        intro.dataset.introMode = 'run';
        intro.style.setProperty('--lp-runway', `${runwayPx}px`);
      } else {
        intro.dataset.introMode = 'reduced';
        scroller.removeEventListener('scroll', onScroll);
        intro.style.removeProperty('--lp-runway');
        intro.style.removeProperty('--p');
        intro.style.removeProperty('--hole');
        intro.style.removeProperty('--hole-y');
      }
    };
    const measure = (): void => {
      delete intro.dataset.introMode; // strip run CSS so natural height is real
      const vh = scroller.clientHeight;
      runwayPx = Math.round(vh * 0.9);
      const natural = hero.offsetHeight;
      const run = !motion.matches && vh >= 50 && runwayPx >= 60 && natural <= vh;
      setMode(run);
      if (run) {
        scroller.removeEventListener('scroll', onScroll);
        scroller.addEventListener('scroll', onScroll, { passive: true });
        onScroll();
      }
    };
    const onResize = (): void => {
      if (raf) cancelAnimationFrame(raf);
      raf = 0;
      measure();
    };
    measure();
    window.addEventListener('resize', onResize);
    if (typeof motion.addEventListener === 'function') motion.addEventListener('change', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      if (typeof motion.removeEventListener === 'function') motion.removeEventListener('change', onResize);
      scroller.removeEventListener('scroll', onScroll);
      if (raf) cancelAnimationFrame(raf);
      delete intro.dataset.introMode;
      intro.style.removeProperty('--lp-runway');
      intro.style.removeProperty('--p');
      intro.style.removeProperty('--hole');
      intro.style.removeProperty('--hole-y');
    };
  }, []);

  return (
    <div className={skin ? `lp lp-skin-${skin}` : 'lp'} id="top">
      <div className="lp-shell">
        <p className="lp-marquee" aria-hidden="true">
          <span>
            ★ welcome to bytescape ★ social, but escape the walled gardens ★ one feed for
            bluesky + mastodon + lemmy &amp; piefed ★ stories! events! a map! ★ no ads, no
            algorithm ★ best viewed with your brain turned on ★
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

        <div className="lp-skinswitch" role="group" aria-label="Compare landing skins">
          <span className="lp-skinswitch-label" aria-hidden="true">skins:</span>
          {(['xp', 'myspace'] as const).map((option) => (
            <button
              key={option}
              type="button"
              className="lp-skinswitch-btn"
              aria-pressed={skin === option}
              onClick={() => selectSkin(option)}
            >
              {option === 'xp' ? 'windows xp' : 'myspace'}
            </button>
          ))}
          {skin && (
            <button
              type="button"
              className="lp-skinswitch-btn"
              aria-pressed={false}
              onClick={() => selectSkin(null)}
            >
              reset
            </button>
          )}
        </div>

        <main>
          <section className="lp-intro" ref={introRef}>
            <div className="lp-intro-stage">
              <section className="lp-hero">
            <div className="lp-hero-copy">
              <p className="lp-eyebrow">▓▒░ bytescape // escape the walled gardens ░▒▓</p>
              <h1>
                break out of
                <br />
                the walled
                <br />
                <em>gardens.</em>
              </h1>
              <p className="lp-lede">
                Bytescape is an open-source social network that rescues your posts, photos, and
                friends from closed platforms, rebuilding your social graph on the open web. Your
                imported archive lands in a customizable profile feed and media vault, and your
                primary feed is curated by your own interests, rather than black box algorithms,
                populated with content from Bluesky, Mastodon, Lemmy, PieFed, and more.
              </p>
              <p className="lp-lede-follow">
                Log in with Bluesky or Mastodon and your identity is linked to the wider open web,
                with the ability for full migration of followers, media, and posts. Self-host your
                own open source social network and reclaim your feeds today!
              </p>
              <div className="lp-actions">
                <button type="button" className="lp-btn lp-btn-primary" onClick={onJoin}>
                  &gt; join with an invite_
                </button>
                <a className="lp-btn lp-btn-ghost" href="#lp-escape">
                  see what it does
                </a>
              </div>
              <p className="lp-fine">
                invite-gated for now · sign in with Bluesky or Mastodon · free · no ads, no
                algorithm — just reverse-chronological
              </p>

              {skin === 'myspace' && (
                <div aria-hidden="true">
                  <div className="lp-song-player">
                    <span className="lp-song-eq">
                      <i />
                      <i />
                      <i />
                      <i />
                    </span>
                    <span className="lp-song-title">♫ now playing: bytescape_theme_FINAL_v2.mp3</span>
                  </div>
                  <div className="lp-top8">
                    <p className="lp-top8-title">★ my top 8 ★</p>
                    <ol className="lp-top8-list">
                      {TOP8.map((name, i) => (
                        <li className="lp-top8-item" key={name}>
                          <b>{i + 1}</b> {name}
                        </li>
                      ))}
                    </ol>
                  </div>
                </div>
              )}
            </div>
            <figure className="lp-hero-thumb">
              <img src={feedShot} alt="" />
            </figure>
          </section>
            </div>
            <div className="lp-wall" aria-hidden="true">
              <p className="lp-h1-graffiti">
                break out of
                <br />
                the walled
                <br />
                gardens.
              </p>
            </div>
            <p className="lp-scroll-hint" aria-hidden="true">
              scroll to break through &gt;
            </p>
          </section>

          <section className="lp-escape" id="lp-escape" aria-labelledby="lp-escape-title">
            <div className="lp-section-head">
              <p className="lp-kicker">the killer feature — import + social graph reconstruction</p>
              <h2 id="lp-escape-title">rescue your archive. find your people.</h2>
              <p className="lp-section-sub">
                One click through the whole flow: upload, vault, match, follow.
              </p>
            </div>
            <ol className="lp-flow">
              {FLOW_STEPS.map((step, i) => (
                <li key={step.icon} className="lp-flow-step">
                  <span className="lp-flow-step-number" aria-hidden="true">
                    {String(i + 1).padStart(2, '0')}
                  </span>
                  <span className="lp-flow-icon" aria-hidden="true">
                    <ModuleIcon name={step.icon} size={32} />
                  </span>
                  <h3>{step.title}</h3>
                  <p>{step.body}</p>
                </li>
              ))}
            </ol>
          </section>

          <section className="lp-interests" aria-labelledby="lp-interests-title">
            <div className="lp-section-head">
              <p className="lp-kicker">the actual mechanism - how your feed gets filled</p>
              <h2 id="lp-interests-title">you pick your interests, there&apos;s no algorithm.</h2>
              <p className="lp-section-sub">
                we give users control - no spyware/tracking, no black-box algorithms, no ads
              </p>
            </div>
            <div className="lp-theme-window">
              <div className="lp-window">
                <div className="lp-window-bar">
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-dot" aria-hidden="true" />
                  <span className="lp-window-url">interests - pick your topics</span>
                  <span className="lp-window-tag">interest picker</span>
                </div>
                <div className="lp-window-body lp-window-customize">
                  <div className="lp-chips" aria-label="Interest examples">
                    {INTEREST_CATEGORIES.flatMap((category) => category.interests.slice(0, 1))
                      .slice(0, 12)
                      .map((interest) => (
                        <span key={interest.id} className="lp-chip">
                          {interest.emoji} {interest.label}
                        </span>
                      ))}
                  </div>
                </div>
              </div>
            </div>
          </section>

          <section className="lp-features" aria-labelledby="lp-features-title">
            <div className="lp-section-head">
              <p className="lp-kicker">the whole product, no fluff</p>
              <h2 id="lp-features-title">everything bytescape does.</h2>
            </div>
            <div className="lp-feature-grid">
              {FEATURES.map((feature) => (
                <article key={feature.title} className="lp-feature">
                  <span className="lp-feature-icon" aria-hidden="true">
                    <ModuleIcon name={feature.icon} size={32} />
                  </span>
                  <h3>{feature.title}</h3>
                  <p>{feature.body}</p>
                </article>
              ))}
            </div>
          </section>

          <section className="lp-shots" aria-labelledby="lp-shots-title">
            <div className="lp-section-head">
              <p className="lp-kicker">the reveal</p>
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
                counting you. sign the guestbook by joining — the code underneath is real:{' '}
                <a href={REPO_URL}>github.com/robbietherobot64/Bytescape</a> runs this site.)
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
