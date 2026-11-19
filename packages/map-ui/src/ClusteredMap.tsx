// ClusteredMap — the shared Leaflet + OpenStreetMap raster-tile wrapper (D1).
// Leaflet mutates the DOM, so the wrapper owns the `L.map` instance in a ref
// and reconciles markers imperatively on prop changes; no React-Leaflet.
// Exact-coordinate grouping happens in data prep (grouping.ts); this
// component renders one pin per grouped point and lets markercluster merge
// visually-nearby distinct pins at low zoom (D2). Full teardown on unmount —
// both hosts unmount the Events surface via React.lazy.

import { useEffect, useRef } from "react";
import L from "leaflet";
import "leaflet.markercluster";
import "leaflet/dist/leaflet.css";
import "leaflet.markercluster/dist/MarkerCluster.css";
import "leaflet.markercluster/dist/MarkerCluster.Default.css";
// Leaflet's default marker icon auto-detection breaks under bundlers: the
// images live outside the CSS graph, Vite never emits them, and markers
// render as broken-image placeholder squares. Pin the bundled asset URLs.
import markerIconUrl from "leaflet/dist/images/marker-icon.png";
import markerIcon2xUrl from "leaflet/dist/images/marker-icon-2x.png";
import markerShadowUrl from "leaflet/dist/images/marker-shadow.png";
import type { MapCard, MapPoint } from "./grouping";

const OSM_TILES = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";
// OSM attribution is mandatory (tile usage policy).
const OSM_ATTRIBUTION =
  '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a> contributors';

// Restores the standard pin graphic on every surface (Events + Exchange)
// with the hashed URLs Vite emits for the imported assets above.
L.Icon.Default.mergeOptions({
  iconUrl: markerIconUrl,
  iconRetinaUrl: markerIcon2xUrl,
  shadowUrl: markerShadowUrl,
});

export interface ClusteredMapProps {
  /** Grouped pins (one per exact location, ≥ 1 card each). */
  points: MapPoint[];
  /** Card activation → the surface opens its existing detail view. */
  onCardOpen: (id: string) => void;
  /** Map height (CSS length or px number); width fills the container. */
  height?: number | string;
  className?: string;
}

/** The popup contract: one card row per listing/event at the pin, each
 *  opening that item's existing detail via `onCardOpen`. */
function buildPopup(cards: MapCard[], onOpen: (id: string) => void): HTMLElement {
  const root = document.createElement("div");
  root.className = "mapui-popup";
  for (const card of cards) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = "mapui-card";
    if (card.thumbnail) {
      const img = document.createElement("img");
      img.src = card.thumbnail;
      img.alt = "";
      img.className = "mapui-card-thumb";
      row.appendChild(img);
    }
    const body = document.createElement("span");
    body.className = "mapui-card-body";
    const title = document.createElement("span");
    title.className = "mapui-card-title";
    title.textContent = card.title;
    body.appendChild(title);
    if (card.location) {
      const loc = document.createElement("span");
      loc.className = "mapui-card-location";
      loc.textContent = card.location;
      body.appendChild(loc);
    }
    row.appendChild(body);
    row.addEventListener("click", () => onOpen(card.id));
    root.appendChild(row);
  }
  return root;
}

export default function ClusteredMap({
  points,
  onCardOpen,
  height = 480,
  className,
}: ClusteredMapProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<L.Map | null>(null);
  const clusterRef = useRef<L.MarkerClusterGroup | null>(null);
  // Latest callback without re-creating markers on identity churn.
  const onCardOpenRef = useRef(onCardOpen);
  onCardOpenRef.current = onCardOpen;
  // Fit the viewport once per point-set, not per re-render.
  const fittedKeyRef = useRef("");

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const map = L.map(el, { scrollWheelZoom: true });
    L.tileLayer(OSM_TILES, {
      attribution: OSM_ATTRIBUTION,
      maxZoom: 19,
      // OSM tile usage policy: identify the app.
      className: "mapui-tiles",
    }).addTo(map);
    map.setView([20, 0], 2);
    const cluster = L.markerClusterGroup();
    map.addLayer(cluster);
    mapRef.current = map;
    clusterRef.current = cluster;
    return () => {
      // Full cleanup: remove() tears down the map, layers and listeners.
      map.remove();
      mapRef.current = null;
      clusterRef.current = null;
    };
  }, []);

  useEffect(() => {
    const map = mapRef.current;
    const cluster = clusterRef.current;
    if (!map || !cluster) return;
    cluster.clearLayers();
    for (const point of points) {
      const marker = L.marker([point.lat, point.lng]);
      marker.bindPopup(buildPopup(point.cards, (id) => onCardOpenRef.current(id)), {
        maxWidth: 280,
      });
      cluster.addLayer(marker);
    }
    const key = points
      .map((p) => p.key)
      .slice()
      .sort()
      .join(";");
    if (points.length > 0 && key !== fittedKeyRef.current) {
      fittedKeyRef.current = key;
      const bounds = L.latLngBounds(points.map((p) => [p.lat, p.lng] as [number, number]));
      map.fitBounds(bounds, { padding: [40, 40], maxZoom: 15 });
    }
    // The container may have just mounted/reshown — let Leaflet measure it.
    const timer = window.setTimeout(() => map.invalidateSize(), 0);
    return () => window.clearTimeout(timer);
  }, [points]);

  return (
    <div
      ref={containerRef}
      className={className ? `mapui-map ${className}` : "mapui-map"}
      style={{ height, width: "100%" }}
      role="application"
      aria-label="Map of items with coordinates"
    />
  );
}
