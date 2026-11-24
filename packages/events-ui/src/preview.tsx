import { useEffect, useState } from "react";
import { eventsApi } from "./api";
import type { EventItem, LinkPreviewData } from "./api";

/** The event's external link: server-derived `event.link` first (single
 * source of truth), then structured `uris` (image entries are matched
 * case-insensitively by `contains("image")`, covering Mobilizon's
 * "Event Image" rows), then the first URL in the description — `www.`
 * bare domains included, https prepended. Kept as a client-side fallback
 * for older bundles/servers without the `link` field. */
export function eventLink(event: EventItem): string | null {
  if (event.link) return event.link;
  const uri = event.uris?.find(
    (u) =>
      /^https?:\/\//.test(u.uri) &&
      !(u.name ?? "").toLowerCase().includes("image"),
  );
  if (uri) return uri.uri;
  const match = event.description?.match(/https?:\/\/[^\s)]+/);
  if (match) return match[0];
  const bare = event.description?.match(/\bwww\.[^\s)]+/);
  return bare ? `https://${bare[0]}` : null;
}

/** Minimal HTML-entity decode for OG tags (source pages emit &amp;/&mdash;). */
function decodeEntities(value?: string | null): string | undefined {
  if (!value) return undefined;
  return value
    .replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)))
    .replace(/&#x([0-9a-f]+);/gi, (_, n) => String.fromCharCode(parseInt(n, 16)))
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;|&apos;/g, "'")
    .replace(/&mdash;/g, "\u2014")
    .replace(/&ndash;/g, "\u2013")
    .replace(/&hellip;/g, "\u2026")
    .replace(/&nbsp;/g, " ");
}

/** Link preview in the media slot — only for events without an image.
 * Shared by the card list and the detail surface so both media slots obey
 * the same rule: attached image first (caller decides), OG preview here;
 * the OG image only renders when the fetch yields one, otherwise the
 * domain/title text stands in — never a broken image. */
export function EventLinkPreview({ url }: { url: string }) {
  const [data, setData] = useState<LinkPreviewData | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    setData(null);
    setFailed(false);
    eventsApi
      .og(url)
      .then((d) => {
        if (alive) setData(d);
      })
      .catch(() => {
        if (alive) setFailed(true);
      });
    return () => {
      alive = false;
    };
  }, [url]);

  const domain = (() => {
    try {
      return new URL(url).hostname.replace(/^www\./, "");
    } catch {
      return url;
    }
  })();
  const title = decodeEntities(data?.title) || decodeEntities(data?.site_name) || domain;
  const description = decodeEntities(data?.description);
  const image = data?.image;

  return (
    <a
      className="ev-link-card"
      href={url}
      target="_blank"
      rel="noreferrer"
      onClick={(e) => e.stopPropagation()}
    >
      {image && (
        <img
          className="ev-link-thumb"
          src={image}
          alt=""
          loading="lazy"
          onError={(e) => {
            (e.target as HTMLImageElement).style.display = "none";
          }}
        />
      )}
      <div className="ev-link-body">
        {failed ? (
          <>
            <strong className="ev-link-title">{domain}</strong>
            <span className="ev-link-domain">{url}</span>
          </>
        ) : (
          <>
            <strong className="ev-link-title">{title}</strong>
            {description ? (
              <p className="ev-link-desc">{description}</p>
            ) : !data ? (
              <p className="ev-link-desc ev-muted">Loading preview…</p>
            ) : null}
            <span className="ev-link-domain">{domain}</span>
          </>
        )}
      </div>
    </a>
  );
}
