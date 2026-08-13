/**
 * Theme + custom CSS engine (BYTES-54, FR-9).
 *
 * Theme application:
 *   - `applyThemeClass` drives `body.theme-*`, re-skinning the whole app
 *     through the CSS custom-property overrides in styles.css (R-10: the
 *     selected theme applies app-wide by default; the profile-only opt-out is
 *     `users.theme_app_wide`).
 *
 * Custom CSS sanitization:
 *   - `sanitizeCustomCss` is the authoritative allowlist sanitizer. It runs at
 *     INJECTION time (not just save time), so even a hostile string stored in
 *     `users.custom_css` is neutralized before it reaches the DOM.
 *   - Only allowlisted properties survive; values containing `url(...)`,
 *     `javascript:`, `expression(`, or `@import` are dropped; `!important` is
 *     stripped; `z-index` is capped so custom CSS can never overlay app chrome
 *     (toasts/overlays sit at ≥ 8000).
 *   - Selectors are validated per simple-selector: ids, attribute selectors,
 *     `html`/`body`/`:root`/universal, functional pseudos beyond the allowlist,
 *     and any selector targeting known edit-chrome classes are dropped.
 *   - Every surviving rule is scoped under `body:not(.bs-edit-mode)` — the
 *     profile screen toggles `bs-edit-mode` on `<body>` whenever edit chrome
 *     (toolbar, theme editor, palette, edit/sections/composer/delete modals)
 *     is on screen, so custom CSS can NEVER affect edit-mode chrome. Preview
 *     mode is not edit chrome and keeps custom CSS applied.
 */

const THEME_PREFIX = "theme-";
const EDIT_CHROME_CLASS = "bs-edit-mode";
const STYLE_ID = "bytescape-custom-css";

/** localStorage key for the signed-in user's cached appearance (ThemeRoot). */
export const APPEARANCE_CACHE_KEY = "bytescape_appearance_cache";

/** Properties custom CSS may set. Position is deliberately excluded. */
const SAFE_PROPERTIES = new Set([
  "background", "background-color", "background-image", "background-size",
  "background-position", "background-repeat", "background-blend-mode",
  "color", "caret-color", "accent-color",
  "font", "font-family", "font-size", "font-weight", "font-style",
  "font-variant", "font-stretch", "font-kerning", "font-variant-caps",
  "line-height", "letter-spacing", "text-align", "text-decoration",
  "text-decoration-color", "text-decoration-style", "text-decoration-thickness",
  "text-shadow", "text-transform", "text-overflow", "text-indent", "text-justify",
  "white-space", "word-break", "word-wrap", "tab-size",
  "padding", "padding-top", "padding-right", "padding-bottom", "padding-left",
  "margin", "margin-top", "margin-right", "margin-bottom", "margin-left",
  "border", "border-width", "border-style", "border-color",
  "border-top", "border-right", "border-bottom", "border-left",
  "border-top-color", "border-right-color", "border-bottom-color", "border-left-color",
  "border-top-style", "border-right-style", "border-bottom-style", "border-left-style",
  "border-top-width", "border-right-width", "border-bottom-width", "border-left-width",
  "border-radius",
  "box-shadow", "outline", "outline-color", "outline-style", "outline-width", "outline-offset",
  "width", "height", "min-width", "max-width", "min-height", "max-height",
  "display", "overflow", "overflow-x", "overflow-y", "visibility", "float", "clear",
  "opacity", "transform", "transform-origin",
  "transition", "transition-property", "transition-duration",
  "transition-timing-function", "transition-delay",
  "animation", "animation-name", "animation-duration", "animation-delay",
  "animation-iteration-count", "animation-direction", "animation-timing-function",
  "animation-fill-mode", "animation-play-state",
  "cursor", "gap", "row-gap", "column-gap",
  "flex", "flex-direction", "flex-wrap", "flex-grow", "flex-shrink", "flex-basis",
  "justify-content", "align-items", "align-content", "align-self", "order",
  "grid", "grid-template-columns", "grid-template-rows", "grid-column",
  "grid-row", "grid-area", "grid-auto-columns", "grid-auto-rows",
  "list-style", "list-style-type", "list-style-position",
  "filter", "backdrop-filter", "mix-blend-mode",
  "vertical-align", "object-fit", "object-position",
  "content", "quotes", "clip-path",
  "scrollbar-width", "scrollbar-color",
  "z-index",
]);

/** Functional pseudos custom CSS may use. `:is/:not/:has` are excluded
 *  because they can smuggle `body`, `#id`, or attribute selectors in. */
const SAFE_PSEUDO_CLASSES = new Set([
  "hover", "focus", "focus-within", "focus-visible", "active", "visited",
  "link", "target", "first-child", "last-child", "only-child",
  "first-of-type", "last-of-type", "only-of-type",
  "nth-child", "nth-last-child", "nth-of-type", "nth-last-of-type",
  "empty", "disabled", "enabled", "checked", "required", "optional",
  "read-only", "read-write", "placeholder-shown", "default",
]);

const SAFE_PSEUDO_ELEMENTS = new Set([
  "before", "after", "selection", "placeholder", "first-line",
  "first-letter", "marker", "backdrop",
]);

/** Selector fragments that would let custom CSS reach app or edit chrome.
 *  Matches class-token PREFIXES (after a `.`, space, or combinator), so
 *  `.pt-save` / `.te-title` / `.tab-item` are caught. */
const EDIT_CHROME_SELECTOR_RE =
  /(^|[.\s#>+~(),:])(profile-toolbar|pt-|palette|theme-editor|te-|edit-form|ef-|sections-|composer-|delete-|dp-|coachmark|cm-|tab-|source-sidebar|social-panel|mobile-nav|settings-|appearance-|css-editor|cce-|bs-edit)/i;

const DANGEROUS_VALUE_RE =
  /url\s*\(|javascript:|expression\s*\(|@import|behavior\s*:|-moz-binding|position\s*:/i;

/** Parse a declaration value split on `;` — honors strings and parens. */
function splitDeclarations(body: string): string[] {
  const out: string[] = [];
  let cur = "";
  let depth = 0;
  let quote: string | null = null;
  for (let i = 0; i < body.length; i++) {
    const c = body[i];
    if (quote) {
      cur += c;
      if (c === "\\") {
        if (i + 1 < body.length) { cur += body[i + 1]; i++; }
      } else if (c === quote) {
        quote = null;
      }
      continue;
    }
    if (c === '"' || c === "'") { quote = c; cur += c; continue; }
    if (c === "(") { depth++; cur += c; continue; }
    if (c === ")") { depth--; cur += c; continue; }
    if (c === ";" && depth === 0) { out.push(cur); cur = ""; continue; }
    cur += c;
  }
  if (cur.trim()) out.push(cur);
  return out;
}

function sanitizeDeclarations(body: string): string {
  const kept: string[] = [];
  for (const raw of splitDeclarations(body)) {
    const colon = raw.indexOf(":");
    if (colon < 0) continue;
    const prop = raw.slice(0, colon).trim().toLowerCase();
    if (!SAFE_PROPERTIES.has(prop)) continue;
    let value = raw.slice(colon + 1).trim();
    if (!value || DANGEROUS_VALUE_RE.test(value)) continue;
    value = value.replace(/\s*!important\s*$/i, "").trim();
    if (!value) continue;
    if (prop === "z-index") {
      const z = Number.parseInt(value, 10);
      if (Number.isNaN(z) || z > 999) continue;
    }
    kept.push(`${prop}: ${value};`);
  }
  return kept.join(" ");
}

/** True when every token in a selector is safe. */
function isSafeSelector(sel: string): boolean {
  if (/#/.test(sel)) return false; // ids
  if (/\[/.test(sel)) return false; // attribute selectors
  if (/\bhtml\b|\bbody\b|:root/.test(sel)) return false;
  if (/(^|[\s>+~,()])\*(?=[\s>+~,.:#]|$)/.test(sel)) return false; // universal
  if (EDIT_CHROME_SELECTOR_RE.test(sel)) return false;

  const tokens = sel.split(/[\s>+~]+/).filter(Boolean);
  for (let token of tokens) {
    token = token.replace(/::?[a-zA-Z-]+(?:\([^()]*\))?/g, (m) => {
      const name = m.replace(/^::?/, "").split("(")[0]!;
      const allowed = m.startsWith("::")
        ? SAFE_PSEUDO_ELEMENTS.has(name)
        : SAFE_PSEUDO_CLASSES.has(name);
      return allowed ? "" : "__UNSAFE_PSEUDO__";
    });
    if (token.includes("__UNSAFE_PSEUDO__")) return false;
    if (!/^(?:[a-zA-Z_][a-zA-Z0-9_-]*|\.-?[a-zA-Z_][a-zA-Z0-9_-]*)+$/.test(token)) {
      return false;
    }
  }
  return true;
}

/** Read a quoted string starting at `i` (css[i] is the opening quote).
 *  Returns the index of the closing quote. */
function skipString(css: string, i: number): number {
  const quote = css[i];
  i++;
  while (i < css.length) {
    if (css[i] === "\\") { i += 2; continue; }
    if (css[i] === quote) return i;
    i++;
  }
  return i;
}

/**
 * Sanitize a custom CSS string. Returns only allowlisted, scoped rules.
 *
 * @param input raw user CSS
 * @param scope selector every rule is scoped under. Defaults to the global
 *   edit-chrome guard; the settings preview passes `.appearance-preview` so
 *   the live sample is isolated from the editor UI.
 */
export function sanitizeCustomCss(input: string, scope = "body:not(.bs-edit-mode)"): string {
  const css = input.replace(/\/\*[\s\S]*?\*\//g, "").trim();
  if (!css) return "";

  const out: string[] = [];
  let i = 0;
  const n = css.length;

  while (i < n) {
    while (i < n && /\s/.test(css[i]!)) i++;
    if (i >= n) break;
    if (css[i] === ";") { i++; continue; }

    // At-rule
    if (css[i] === "@") {
      const atStart = i;
      i++;
      while (i < n && /[a-zA-Z-]/.test(css[i]!)) i++;
      const name = css.slice(atStart, i);
      let prelude = "";
      while (i < n && css[i] !== "{" && css[i] !== ";") { prelude += css[i]; i++; }
      if (css[i] === ";") { i++; continue; } // statement at-rules (@import etc.) dropped
      if (css[i] === "{") {
        const open = i;
        let depth = 0;
        let j = open;
        for (; j < n; j++) {
          const c = css[j];
          if (c === '"' || c === "'") { j = skipString(css, j); continue; }
          if (c === "{") depth++;
          else if (c === "}") { depth--; if (depth === 0) break; }
        }
        if (j >= n) break; // unbalanced — stop
        const block = css.slice(open + 1, j);
        i = j + 1;
        if (name === "@media" || name === "@supports") {
          const inner = sanitizeCustomCss(block, scope);
          if (inner) out.push(`${name} ${prelude.trim()} {\n${inner}\n}`);
        } else if (name === "@keyframes") {
          // Keyframes are inert without an animation referencing them; keep
          // them so `animation: name ...` can drive simple effects.
          out.push(`${name} ${prelude.trim()} {\n${block}\n}`);
        }
        // @import/@charset/@namespace/@font-face/@document — dropped.
        continue;
      }
    }

    // Style rule: selector up to '{'
    let sel = "";
    while (i < n && css[i] !== "{") { sel += css[i]; i++; }
    if (i >= n) break;
    i++; // consume '{'
    let depth = 0;
    let j = i;
    for (; j < n; j++) {
      const c = css[j];
      if (c === '"' || c === "'") { j = skipString(css, j); continue; }
      if (c === "(") depth++;
      else if (c === ")") depth--;
      else if (c === "{") depth++;
      else if (c === "}") { if (depth === 0) break; depth--; }
    }
    if (j >= n) break;
    const body = css.slice(i, j);
    i = j + 1;

    const selectors = sel.split(",").map((s) => s.trim()).filter(Boolean);
    const keptSelectors: string[] = [];
    for (const part of selectors) {
      if (isSafeSelector(part)) keptSelectors.push(`${scope} ${part}`);
    }
    const cleanBody = sanitizeDeclarations(body);
    if (keptSelectors.length > 0 && cleanBody) {
      out.push(`${keptSelectors.join(",\n")} {\n  ${cleanBody}\n}`);
    }
  }

  return out.join("\n");
}

/** Set the active app theme class on `<body>`. Pass null/undefined to clear. */
export function applyThemeClass(themeId: string | null | undefined): void {
  const body = document.body;
  for (const cls of Array.from(body.classList)) {
    if (cls.startsWith(THEME_PREFIX)) body.classList.remove(cls);
  }
  if (themeId) body.classList.add(`${THEME_PREFIX}${themeId}`);
}

export function clearThemeClass(): void {
  applyThemeClass(null);
}

/** Toggle the edit-chrome guard that custom CSS rules are scoped under. */
export function setEditChrome(active: boolean): void {
  document.body.classList.toggle(EDIT_CHROME_CLASS, active);
}

/**
 * Inject (or remove) the sanitized custom CSS stylesheet. The input is ALWAYS
 * run through `sanitizeCustomCss` here, at injection time.
 */
export function applyCustomCss(css: string | null | undefined): void {
  const existing = document.getElementById(STYLE_ID);
  if (existing) existing.remove();
  if (!css || !css.trim()) return;
  const cleaned = sanitizeCustomCss(css);
  if (!cleaned) return;
  const style = document.createElement("style");
  style.id = STYLE_ID;
  style.setAttribute("data-bytescape", "custom-css");
  style.textContent = cleaned;
  document.head.appendChild(style);
}

export function clearCustomCss(): void {
  document.getElementById(STYLE_ID)?.remove();
}
