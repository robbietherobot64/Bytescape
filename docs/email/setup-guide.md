# E-mail setup guide for bytescape.social

Plain-language guide. No prior knowledge assumed.

## 1. The 60-second version

1. Pick a provider from the list below.
2. Sign up and add the domain `bytescape.social` in the provider's dashboard.
3. The dashboard will show you a handful of DNS records (settings entries — see
   section 2). Copy-paste each one into wherever DNS for `bytescape.social` is
   managed (your domain registrar's website, or Cloudflare, or similar).
4. Wait for the provider to say the domain is verified. Done.

Budget-friendly providers for custom-domain mail (pick any; each link is that
provider's own setup docs):

- **Migadu** — one flat price covers as many mailboxes as you want; simplest
  option for a small domain. <https://migadu.com/support>
- **Fastmail** — polished web and mobile apps, about $5/month per user.
  <https://www.fastmail.help/hc/en-us/sections/1500000062601-Domain-setup>
- **Proton Mail** — privacy-focused, based in Switzerland.
  <https://proton.me/support/custom-domain>
- **Google Workspace** — the familiar Gmail, but pricier (roughly $7+/month
  per user). <https://support.google.com/a/answer/140034>

## 2. What the jargon means

- **MX** — the entry that tells the internet which computers accept incoming
  mail for your domain. Without it, mail sent to `you@bytescape.social` is
  bounced back to the sender as undeliverable.
- **SPF** — a published list of which servers are allowed to send mail as
  your domain. Without it, Gmail and friends may file your outgoing mail as
  spam or reject it outright.
- **DKIM** — a cryptographic signature attached to your outgoing mail that
  proves it really came from your domain. Without it, your outgoing mail
  frequently ends up in spam folders.
- **DMARC** — a policy telling mail receivers what to do when a message fails
  the SPF/DKIM checks (reject it, quarantine it, or just report). Without it,
  anyone can send mail pretending to be `@bytescape.social`, and your own
  mail gets no protection either.
- **SMTP** — the rules mail servers use to hand mail to each other; it is the
  "sending" half of e-mail (reading mail is a different thing). Without SMTP
  login credentials stored on the server, the automated sender has no way to
  log in and send anything.

## 3. Example record table (Fastmail)

**WARNING: the exact values come from YOUR provider's dashboard after you add
the domain there — copy them from your provider, never from this doc. Every
provider-specific value below is marked EXAMPLE and is a placeholder only;
this table just shows the shape of what you'll paste.**

| What it does         | Type  | Host / name      | Value                                       |
| -------------------- | ----- | ---------------- | ------------------------------------------- |
| Incoming mail        | MX    | `@`              | EXAMPLE server name from dashboard (+ EXAMPLE priority) |
| Incoming mail (backup) | MX  | `@`              | EXAMPLE second server name from dashboard  |
| Says who may send    | TXT   | `@`              | EXAMPLE line listing your provider's sending servers |
| Signs outgoing mail  | CNAME | EXAMPLE name from dashboard | EXAMPLE long key value from dashboard |
| Anti-abuse policy    | TXT   | `_dmarc`         | EXAMPLE policy text from dashboard          |

## 4. What to paste back to me

Send exactly these three things:

1. The provider you chose (e.g. Migadu, Fastmail…).
2. The mailbox address you created (e.g. `hello@bytescape.social`).
3. Yes/no on storing an SMTP password in the server's `.env` file.

Why the third one matters: the automated digest/patch-report sender is already
wired up but is waiting on those credentials — without them, nothing gets
emailed.

## 5. The honest fine print

Nothing can be sent until the mailbox exists and the SMTP credentials are
provided; this guide covers the DNS side only.
