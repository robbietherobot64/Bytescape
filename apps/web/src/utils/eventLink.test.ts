import { describe, expect, it } from "vitest";
import { eventLink } from "../../../../packages/events-ui/src/preview";
import type { EventItem } from "../../../../packages/events-ui/src/api";

// Deep import of the browser-free module (the events-ui barrel pulls
// EventsLayout → map-ui → leaflet, which reads `document` at module load —
// same constraint documented in sourcesPanel.test.tsx).

function makeEvent(overrides: Partial<EventItem> = {}): EventItem {
  return {
    id: "at://did:plc:x/community.lexicon.calendar.event/abc",
    cid: "bafy",
    name: "Test Event",
    status: "upcoming",
    uris: [],
    author: {
      did: "did:plc:x",
      url: "https://bsky.app/profile/did:plc:x",
      handle: "x.example",
    },
    is_upcoming: true,
    rsvp_counts: { going: 0, interested: 0, notgoing: 0 },
    likes_count: 0,
    replies_count: 0,
    ...overrides,
  };
}

describe("eventLink", () => {
  it("prefers the server-derived link field", () => {
    const event = makeEvent({
      link: "https://server.example/preview",
      uris: [
        { name: "Attachment", uri: "https://uri.example/page" },
      ],
      description: "https://desc.example/page",
    });
    expect(eventLink(event)).toBe("https://server.example/preview");
  });

  it("skips image uris by case-insensitive name match (Mobilizon 'Event Image')", () => {
    const event = makeEvent({
      uris: [
        { name: "Event Image", uri: "https://cdn.example/flyer.jpg" },
        { name: "Attachment", uri: "https://example.com/tickets" },
      ],
    });
    expect(eventLink(event)).toBe("https://example.com/tickets");
  });

  it("falls back to the first non-image http uri", () => {
    const event = makeEvent({
      uris: [
        { name: "Attachment", uri: "https://example.com/tickets" },
        { name: "Attachment", uri: "https://example.com/other" },
      ],
    });
    expect(eventLink(event)).toBe("https://example.com/tickets");
  });

  it("falls back to the first https URL in the description", () => {
    const event = makeEvent({
      uris: [],
      description: "RSVP at https://example.com/rsvp now",
    });
    expect(eventLink(event)).toBe("https://example.com/rsvp");
  });

  it("prepends https to a bare www. domain in the description", () => {
    const event = makeEvent({
      uris: [],
      description: "see www.example.com for details",
    });
    expect(eventLink(event)).toBe("https://www.example.com");
  });

  it("returns null when there is no link anywhere", () => {
    expect(eventLink(makeEvent({ uris: [], description: "no urls here" }))).toBeNull();
    expect(eventLink(makeEvent({ uris: [] }))).toBeNull();
  });
});
