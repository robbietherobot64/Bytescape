import {
  Archive,
  ArrowDownToLine,
  ArrowUpRight,
  CalendarDays,
  MessagesSquare,
  Repeat2,
  Rss,
  SlidersHorizontal,
  UserCheck,
} from 'lucide-react'

// `/login` is not an app route (App.tsx isKnownPath excludes it → SPA 404);
// `/app` is the canonical app-shell deep link and renders the auth flow.
const LOGIN_URL = 'https://bytescape.social/app'
const JOIN_URL = 'https://bytescape.social/?join=1'
const WIKI_URL = 'https://bytescape.social/wiki/'
const FAQ_URL = 'https://bytescape.social/wiki/#/faq.md'
const GITHUB_URL = 'https://github.com/robbietherobot64/Bytescape'

const flow = [
  { icon: ArrowDownToLine, title: 'Upload your archive', body: 'Facebook, Instagram, Threads, Mastodon export — we walk you through the process.' },
  { icon: Archive, title: 'Everything lands in your vault', body: 'Posts, photos and videos become living content again.' },
  { icon: UserCheck, title: 'Your contacts are matched', body: 'Imported contacts matched against the network: one-click follow.' },
  { icon: Rss, title: 'Your feed fills with real people', body: 'Old friends, live again — and when new ones arrive, you’ll know.' },
]

const features = [
  { icon: ArrowDownToLine, title: 'Escape the walled gardens', body: 'Facebook, Instagram, Threads GDPR archives in; your photos, posts and videos become living content again.' },
  { icon: Rss, title: 'One feed, the whole open web', body: 'One chronological feed, curated by your interests — no ads, no algorithm. Link Bluesky and Mastodon: content flows in, your posts publish back out, fed from across the open web.' },
  { icon: MessagesSquare, title: 'Find your communities', body: 'Native groups are coming to Bytescape — communities are core to the network. Today they bridge in from Lemmy and PieFed: hearts, upvotes and replies intact.' },
  { icon: CalendarDays, title: 'Events, classifieds & a map', body: 'Find what’s on near you; classifieds live in beta with a real map view.' },
  { icon: SlidersHorizontal, title: 'Your profile, your rules', body: 'Drag-and-drop widget grid, six preset themes, custom CSS.' },
  { icon: Repeat2, title: 'Many accounts, one login', body: 'Switch between your connected Bluesky and Mastodon accounts from one corner.' },
]

const interests = ['Books', 'Manga', 'Anime', 'Movies', 'Writing', 'Photography', 'History', 'Rock', 'Jazz', 'Retro gaming', 'Woodworking', 'Programming']

const shots = [
  {
    src: '/images/feed.webp',
    className: 'shot-wide',
    alt: 'Bytescape chronological feed with posts from Bluesky and Mastodon',
    title: 'The wall:',
    caption: ' one chronological feed. The Mushroom post is from Bluesky, the one under it from Mastodon — no protocol badges needed to tell them apart, and no ranking tricks deciding what you see. Story circles on top, your hashtag and feed sources on the right.',
  },
  {
    src: '/images/groups.webp',
    className: '',
    alt: 'Lemmy and PieFed groups inside Bytescape',
    title: 'Groups:',
    caption: ' Lemmy and PieFed communities in the same app as your microblogging. Posts keep their hearts, upvotes and reply counts.',
  },
  {
    src: '/images/themes.webp',
    className: '',
    alt: 'Bytescape profile theme customization controls',
    title: 'Themes:',
    caption: ' six presets — Default, 1999, XP, Retrofuturistic, Light, Dark — plus per-color overrides you can tweak yourself.',
  },
  {
    src: '/images/stories.webp',
    className: 'shot-mobile',
    alt: 'Full-screen Bytescape Stories on a phone',
    title: 'Stories, on your phone:',
    caption: ' vertical, full-screen, Mastodon post included. The web app works at phone width — no app store required.',
  },
]

function SectionHead({ title, id, sub }: { title: string; id: string; sub?: string }) {
  return (
    <div className="section-head">
      <h2 id={id}>{title}</h2>
      {sub && <p className="section-sub">{sub}</p>}
    </div>
  )
}

export default function InfoHome() {
  return (
    <main id="main" className="info-site">
      <nav className="site-nav" aria-label="Homepage sections">
        <a className="site-brand" href="#main" aria-label="Bytescape home">
          <img src="/brand/logo-mark.svg" alt="" />
          <span>bytescape_</span>
        </a>
        <div className="site-section-links">
          <a href="#archive">archive</a>
          <a href="#features">features</a>
          <a href="#screenshots">screenshots</a>
        </div>
        <div className="account-links">
          <a href={LOGIN_URL} target="_blank" rel="noreferrer">sign in</a>
          <a className="nav-join" href={JOIN_URL} target="_blank" rel="noreferrer">[ join ]</a>
        </div>
      </nav>

      <header className="site-title-block">
        <h1 id="bytescape-title" tabIndex={-1} aria-label="BYTESCAPE">
          {'BYTESCAPE'.split('').map((letter, index) => <span className="title-letter" aria-hidden="true" key={`${letter}-${index}`}>{letter}</span>)}
        </h1>
        <div className="title-afterline"><span>OPEN SOURCE</span><span>USER CURATED</span><span>NO ADS</span></div>
      </header>

      <section id="archive" className="info-section archive-section" aria-labelledby="archive-title">
        <SectionHead
          title="Escape the walled gardens"
          id="archive-title"
          sub="Bytescape imports your posts, photos, and videos, matches your contacts, and gives you one chronological feed. Importing doesn’t just create an archive—it lets you keep using your content and connections on the open web going forward."
        />
        <ol className="archive-flow">
          {flow.map((step, index) => {
            const Icon = step.icon
            return (
              <li key={step.title}>
                <span className="flow-number">{String(index + 1).padStart(2, '0')}</span>
                <Icon className="flow-icon" aria-hidden="true" />
                <h3>{step.title}</h3>
                <p>{step.body}</p>
              </li>
            )
          })}
        </ol>
      </section>

      <section id="interests" className="info-section interests-section" aria-labelledby="interests-title">
        <SectionHead
          title="You pick your interests, there’s no algorithm."
          id="interests-title"
          sub="We give users control — no spyware/tracking, no black-box algorithms, no ads."
        />
        <div className="interest-window">
          <div className="window-bar">
            <span className="window-dots" aria-hidden="true"><i /><i /><i /></span>
            <span>interests — pick your topics</span>
            <span className="window-tag">INTEREST PICKER</span>
          </div>
          <div className="interest-chips" aria-label="Interest examples">
            {interests.map((interest) => <span key={interest}>{interest}</span>)}
          </div>
          <div className="interest-status"><span>12 TOPICS SELECTABLE</span><span>FEED: REVERSE CHRONOLOGICAL</span></div>
        </div>
      </section>

      <section id="features" className="info-section features-section" aria-labelledby="features-title">
        <SectionHead title="Everything Bytescape does." id="features-title" />
        <div className="feature-grid">
          {features.map((feature) => {
            const Icon = feature.icon
            return (
              <article key={feature.title}>
                <Icon aria-hidden="true" />
                <h3>{feature.title}</h3>
                <p>{feature.body}</p>
              </article>
            )
          })}
        </div>
      </section>

      <section id="screenshots" className="info-section shots-section" aria-labelledby="shots-title">
        <SectionHead
          title="Screenshots of the actual app"
          id="shots-title"
          sub="Not mockups. These are Bytescape running, taken from the project’s QA capture set."
        />
        <div className="shot-grid">
          {shots.map((shot) => (
            <figure key={shot.src} className={shot.className}>
              <div className="shot-frame"><img src={shot.src} alt={shot.alt} loading="lazy" /></div>
              <figcaption><span>screenshot.jpg</span><p><strong>{shot.title}</strong>{shot.caption}</p></figcaption>
            </figure>
          ))}
        </div>
      </section>

      <section className="guestbook" aria-label="No tracking note">
        <p className="guestbook-title">◆ WELCOME, TRAVELER ◆</p>
        <p>This page ships no tracking scripts — no cookies, no analytics, nothing counting you. The code underneath is real: <a href={GITHUB_URL} target="_blank" rel="noreferrer">github.com/robbietherobot64/Bytescape <ArrowUpRight size={13} /></a></p>
      </section>

      <section className="join-cta" aria-labelledby="join-title">
        <div>
          <h2 id="join-title">Your corner of the internet is waiting.</h2>
          <p>Bytescape is invite-gated while it grows. Connect your accounts, bring your old posts, and help build a social network that gives things back.</p>
        </div>
        <div className="cta-actions">
          <a className="terminal-button primary" href={JOIN_URL} target="_blank" rel="noreferrer">&gt; JOIN WITH AN INVITE_</a>
          <a className="terminal-button" href={FAQ_URL} target="_blank" rel="noreferrer">READ THE FAQ</a>
        </div>
      </section>

      <footer className="site-footer">
        <span>bytescape — © 2026 · made by hand on the open web · <a href="#top">replay the escape ↑</a></span>
        <nav aria-label="Project links">
          <a href={WIKI_URL} target="_blank" rel="noreferrer">wiki</a>
          <a href={GITHUB_URL} target="_blank" rel="noreferrer">github</a>
          <a href={FAQ_URL} target="_blank" rel="noreferrer">faq</a>
        </nav>
      </footer>
    </main>
  )
}
