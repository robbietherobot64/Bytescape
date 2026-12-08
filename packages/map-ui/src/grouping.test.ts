import { describe, expect, it } from "vitest";
import { groupPoints } from "./grouping";

interface Item {
  id: string;
  lat?: number | null;
  lng?: number | null;
}

const getCoords = (i: Item) =>
  typeof i.lat === "number" && typeof i.lng === "number"
    ? { lat: i.lat, lng: i.lng }
    : null;
const getCard = (i: Item) => ({ id: i.id, title: i.id });

describe("groupPoints", () => {
  it("merges identical coordinates into one pin with all cards (D2)", () => {
    const items: Item[] = [
      { id: "a", lat: 52.5, lng: 13.4 },
      { id: "b", lat: 52.5, lng: 13.4 },
      { id: "c", lat: 48.85, lng: 2.35 },
    ];
    const points = groupPoints(items, getCoords, getCard);
    expect(points).toHaveLength(2);
    const grouped = points.find((p) => p.key === "52.5,13.4")!;
    expect(grouped.cards.map((c) => c.id)).toEqual(["a", "b"]);
    expect(points.find((p) => p.key === "48.85,2.35")!.cards.map((c) => c.id)).toEqual(["c"]);
  });

  it("excludes items without coordinates — list view keeps them (D7)", () => {
    const items: Item[] = [
      { id: "text-only" },
      { id: "null-coords", lat: null, lng: null },
      { id: "half", lat: 52.5, lng: undefined },
      { id: "mapped", lat: 52.5, lng: 13.4 },
    ];
    const points = groupPoints(items, getCoords, getCard);
    expect(points).toHaveLength(1);
    expect(points[0].cards.map((c) => c.id)).toEqual(["mapped"]);
  });

  it("rejects non-finite and out-of-bounds coordinates", () => {
    const items: Item[] = [
      { id: "nan", lat: NaN, lng: 13.4 },
      { id: "inf", lat: Infinity, lng: 13.4 },
      { id: "oob-lat", lat: 91, lng: 13.4 },
      { id: "oob-lng", lat: 52.5, lng: 181 },
    ];
    expect(groupPoints(items, getCoords, getCard)).toEqual([]);
  });

  it("preserves first-seen order of distinct locations", () => {
    const items: Item[] = [
      { id: "b", lat: 48.85, lng: 2.35 },
      { id: "a", lat: 52.5, lng: 13.4 },
    ];
    expect(groupPoints(items, getCoords, getCard).map((p) => p.key)).toEqual([
      "48.85,2.35",
      "52.5,13.4",
    ]);
  });
});
