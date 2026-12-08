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
    title: 'One feed, the whole open web',
    body: 'One chronological feed, curated by your interests - no ads, no algorithm. Link Bluesky and Mastodon: content flows in, your posts publish back out, fed from across the open web.',
  },
  {
    icon: 'Groups',
    title: 'Find your communities',
    body: 'Native groups are coming to Bytescape - communities are core to the network. Today they bridge in from Lemmy and PieFed: hearts, upvotes and replies intact.',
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

// Broken-wall pixel-field art: the final thumb-slot visual (replaces the
// Feed.png screenshot). Also flown in by the intro fragment, so the landing
// crossfade swaps two identical images at the same rect.
const THUMB_ART = (
  <svg
    className="lp-thumb-art"
    viewBox="0 0 64 48"
    preserveAspectRatio="xMidYMid slice"
    aria-hidden="true"
    focusable="false"
  >
    <rect width="64" height="48" fill="#16233d" />
    <rect x="46" y="4" width="8" height="8" fill="#f5d76e" />
    <rect x="8" y="5" width="1" height="1" fill="#ffffff" />
    <rect x="20" y="10" width="1" height="1" fill="#ffffff" />
    <rect x="34" y="3" width="1" height="1" fill="#ffffff" />
    <rect x="0" y="30" width="64" height="7" fill="#1b3a24" />
    <rect x="0" y="37" width="64" height="4" fill="#234d2a" />
    <rect x="0" y="41" width="64" height="7" fill="#16213a" />
    {/* brick frame collapsed through the centre, field showing through */}
    <g fill="#3a2a1a">
      <rect x="0" y="0" width="64" height="3" />
      <rect x="0" y="0" width="3" height="48" />
      <rect x="61" y="0" width="3" height="48" />
      <rect x="0" y="45" width="64" height="3" />
      <rect x="3" y="7" width="10" height="4" />
      <rect x="51" y="7" width="10" height="4" />
      <rect x="3" y="14" width="6" height="4" />
      <rect x="55" y="14" width="6" height="4" />
      <rect x="4" y="34" width="8" height="4" />
      <rect x="52" y="34" width="8" height="4" />
    </g>
    <g fill="#24170d">
      <rect x="3" y="11" width="10" height="1" />
      <rect x="51" y="11" width="10" height="1" />
      <rect x="4" y="38" width="8" height="1" />
      <rect x="52" y="38" width="8" height="1" />
    </g>
  </svg>
);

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

  // Scroll-driven intro: four brick quadrants cover the stage and slide
  // outward (transform/opacity only), revealing a pixel field and the hero
  // while the graffiti and a thumb fragment interpolate from measured rects
  // onto the h1 and the thumb slot. All per-frame work is CSS custom props;
  // without JS or under reduced motion the wall never renders.
  useLayoutEffect(() => {
    const intro = introRef.current;
    const scroller = intro?.closest<HTMLElement>('.lp');
    const stage = intro?.querySelector<HTMLElement>('.lp-intro-stage');
    const copy = intro?.querySelector<HTMLElement>('.lp-hero-copy');
    const h1 = intro?.querySelector<HTMLElement>('.lp-hero-copy h1');
    const thumb = intro?.querySelector<HTMLElement>('.lp-hero-thumb');
    const graffiti = intro?.querySelector<HTMLElement>('.lp-h1-graffiti');
    const frag = intro?.querySelector<HTMLElement>('.lp-frag');
    const hero = intro?.querySelector<HTMLElement>('.lp-hero');
    const wallTl = stage?.querySelector<HTMLElement>('.lp-wall-q-tl');
    const wallTr = stage?.querySelector<HTMLElement>('.lp-wall-q-tr');
    const wallBl = stage?.querySelector<HTMLElement>('.lp-wall-q-bl');
    const wallBr = stage?.querySelector<HTMLElement>('.lp-wall-q-br');
    if (
      !intro ||
      !scroller ||
      !stage ||
      !copy ||
      !h1 ||
      !thumb ||
      !graffiti ||
      !frag ||
      !hero ||
      !wallTl ||
      !wallTr ||
      !wallBl ||
      !wallBr
    )
      return;
    const wallQs = [wallTl, wallTr, wallBl, wallBr];
    // No matchMedia at all => treat as reduced motion (safe default).
    const motion =
      typeof window.matchMedia === 'function'
        ? window.matchMedia('(prefers-reduced-motion: reduce)')
        : ({ matches: true } as unknown as MediaQueryList);
    let runwayPx = 0;
    let raf = 0;
    let disposed = false;
    // Re-measure continuity (scroll-jump fix): accumulated delta of the
    // intro's document top between re-measures, plus the last measured doc
    // top. applyFrame adds topOffset to -rect.top so p stays continuous when
    // fonts.ready/resize/skin swap re-measure at a different scroll. Reset to
    // 0/null whenever run mode ends (setMode(false)).
    let topOffset = 0;
    let lastIntroDocTop: number | null = null;

    // Stage-relative anchor rects measured in measure(). Once the stage is
    // pinned (p > 0) these are constant on-screen targets, so every frame
    // is a pure eased lerp between two fixed rects.
    let gLeft = 0;
    let gTop = 0;
    let gW = 0;
    let gEndLeft = 0;
    let gEndTop = 0;
    let fragStartLeft = 0;
    let fragStartTop = 0;
    let fragEndLeft = 0;
    let fragEndTop = 0;

    const applyFrame = (): void => {
      raf = 0;
      if (intro.dataset.introMode !== 'run') return;
      const rect = intro.getBoundingClientRect();
      // topOffset holds the intro's accumulated document-position delta from
      // re-measures (see measure()), so p stays continuous across them.
      const p = Math.min(1, Math.max(0, (-rect.top + topOffset) / runwayPx));
      const e = 1 - Math.pow(1 - p, 3); // easeOutCubic handoff
      intro.style.setProperty('--p', p.toFixed(4));
      // Eased progress (easeOutCubic) exposed for CSS fade timing - the
      // graffiti fades on the same curve as its --gx/--gy motion.
      intro.style.setProperty('--eased', e.toFixed(4));
      intro.style.setProperty('--gx', `${(e * (gEndLeft - gLeft)).toFixed(1)}px`);
      intro.style.setProperty('--gy', `${(e * (gEndTop - gTop)).toFixed(1)}px`);
      intro.style.setProperty(
        '--fx',
        `${(fragStartLeft + e * (fragEndLeft - fragStartLeft)).toFixed(1)}px`,
      );
      intro.style.setProperty(
        '--fy',
        `${(fragStartTop + e * (fragEndTop - fragStartTop)).toFixed(1)}px`,
      );
      // Wall quads are fully faded by p >= 0.625 - from there the hero is
      // on screen over the field, so release inert and let keyboard focus
      // and clicks reach its controls. Re-applied if scrolling back up.
      if (p >= 0.63) hero.removeAttribute('inert');
      else hero.setAttribute('inert', '');
    };
    const onScroll = (): void => {
      if (!raf) raf = requestAnimationFrame(applyFrame);
    };
    const setMode = (on: boolean): void => {
      if (on) {
        intro.dataset.introMode = 'run';
        intro.style.setProperty('--lp-runway', `${runwayPx}px`);
        // The hero (and its buttons) sits behind the opaque wall in run
        // mode: make it inert so keyboard focus can't land on invisible
        // controls; applyFrame releases it once the wall has fully opened
        // (p >= 0.63); removed again whenever run mode ends.
        hero.setAttribute('inert', '');
      } else {
        intro.dataset.introMode = 'reduced';
        hero.removeAttribute('inert');
        topOffset = 0;
        lastIntroDocTop = null;
        scroller.removeEventListener('scroll', onScroll);
        intro.style.removeProperty('--lp-runway');
        intro.style.removeProperty('--p');
        intro.style.removeProperty('--eased');
        intro.style.removeProperty('--gx');
        intro.style.removeProperty('--gy');
        intro.style.removeProperty('--fx');
        intro.style.removeProperty('--fy');
      }
    };
    const measure = (): void => {
      // Strip run CSS and transform props so every rect below is natural.
      delete intro.dataset.introMode;
      intro.style.removeProperty('--p');
      intro.style.removeProperty('--gx');
      intro.style.removeProperty('--gy');
      intro.style.removeProperty('--fx');
      intro.style.removeProperty('--fy');
      const vh = scroller.clientHeight;
      runwayPx = Math.round(vh * 1.75); // ~275vh wrapper including the stage
      // Gate on the copy column alone (thumb excluded) with a 20% allowance
      // so phones and short desktops still get the intro; anything taller
      // falls back to reduced mode (final hero shown immediately).
      const run = !motion.matches && runwayPx >= 60 && copy.offsetHeight <= vh * 1.2;
      setMode(run);
      if (!run) {
        for (const q of wallQs) q.style.removeProperty('background-position');
        return;
      }
      // Intro-document-position continuity across re-measures (fonts.ready,
      // resize, skin swap): the intro top is read from the same natural,
      // strip-applied state every time. Delta it against the previous reading
      // and compensate applyFrame's p by that delta - scroll-invariant, since
      // p = (scrollY - introDocTop + topOffset) collapses to progress against
      // the first-measured doc top regardless of the scroll each measure ran
      // at. Reset to 0/null whenever run mode ends (setMode(false)).
      const introDocTop = intro.getBoundingClientRect().top + scroller.scrollTop;
      if (lastIntroDocTop !== null) topOffset += introDocTop - lastIntroDocTop;
      lastIntroDocTop = introDocTop;
      const stageRect = stage.getBoundingClientRect();
      // Brick seams: each quadrant's gradient starts at its own origin, so
      // shift every tile's background back to the stage's top-left — mortar
      // courses then read as one continuous wall across the center cross.
      // Run mode only; the animation itself stays transform/opacity only.
      const halfW = `${Math.round(stageRect.width / 2)}px`;
      const halfH = `${Math.round(stageRect.height / 2)}px`;
      wallTl.style.backgroundPosition = '0 0';
      wallTr.style.backgroundPosition = `-${halfW} 0`;
      wallBl.style.backgroundPosition = `0 -${halfH}`;
      wallBr.style.backgroundPosition = `-${halfW} -${halfH}`;
      const gRect = graffiti.getBoundingClientRect();
      const hRect = h1.getBoundingClientRect();
      const tRect = thumb.getBoundingClientRect();
      gLeft = gRect.left - stageRect.left;
      gTop = gRect.top - stageRect.top;
      gW = gRect.width;
      gEndLeft = hRect.left - stageRect.left;
      gEndTop = hRect.top - stageRect.top;
      frag.style.width = `${tRect.width}px`;
      const fRect = frag.getBoundingClientRect();
      // Desktop thumb sits in the right column: start the fragment centered
      // below the graffiti (the graffiti's slot is clear once p > 0 hides it
      // behind the wall). Mobile thumb is full-width under the copy: start
      // the fragment near the top instead.
      const thumbOnRight = tRect.left - stageRect.left > stageRect.width * 0.5;
      fragStartLeft = thumbOnRight
        ? gLeft + gW / 2 - fRect.width / 2
        : tRect.left - stageRect.left;
      fragStartTop = thumbOnRight
        ? stageRect.height * 0.78 - fRect.height / 2
        : stageRect.height * 0.06;
      fragEndLeft = tRect.left - stageRect.left;
      fragEndTop = tRect.top - stageRect.top;
      scroller.removeEventListener('scroll', onScroll);
      scroller.addEventListener('scroll', onScroll, { passive: true });
      applyFrame(); // set frame vars synchronously (no one-frame flash)
    };
    const onResize = (): void => {
      if (raf) cancelAnimationFrame(raf);
      raf = 0;
      measure();
    };
    measure();
    window.addEventListener('resize', onResize);
    if (typeof motion.addEventListener === 'function') motion.addEventListener('change', onResize);
    // The pixel webfont swaps in after first paint, growing the copy column
    // and shifting the vertically-centered thumb; re-measure once fonts land
    // so the fragment's end anchor still matches the thumb exactly.
    void (async () => {
      try {
        await document.fonts?.ready;
      } catch {
        /* no font-loading API */
      }
      if (disposed) return;
      measure();
    })();
    return () => {
      disposed = true;
      window.removeEventListener('resize', onResize);
      if (typeof motion.removeEventListener === 'function') motion.removeEventListener('change', onResize);
      scroller.removeEventListener('scroll', onScroll);
      if (raf) cancelAnimationFrame(raf);
      hero.removeAttribute('inert');
      for (const q of wallQs) q.style.removeProperty('background-position');
      delete intro.dataset.introMode;
      intro.style.removeProperty('--lp-runway');
      intro.style.removeProperty('--p');
      intro.style.removeProperty('--eased');
      intro.style.removeProperty('--gx');
      intro.style.removeProperty('--gy');
      intro.style.removeProperty('--fx');
      intro.style.removeProperty('--fy');
    };
    // Re-measure on skin swap: the myspace skin adds the song player and
    // Top 8 to the copy column, which changes the gate and every anchor.
  }, [skin]);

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
              <div className="lp-field" aria-hidden="true" />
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
            <figure className="lp-hero-thumb">{THUMB_ART}</figure>
          </section>
            <div className="lp-wall" aria-hidden="true">
              <span className="lp-wall-q lp-wall-q-tl" />
              <span className="lp-wall-q lp-wall-q-tr" />
              <span className="lp-wall-q lp-wall-q-bl" />
              <span className="lp-wall-q lp-wall-q-br" />
            </div>
            <div className="lp-frag" aria-hidden="true">{THUMB_ART}</div>
            <p className="lp-h1-graffiti" aria-hidden="true">break out</p>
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
