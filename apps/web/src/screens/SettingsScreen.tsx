import { useState, useEffect, useCallback, type ReactElement } from 'react';
import {
  settingsApi,
  muteApi,
  apiErrorDisplay,
  applyAppTheme,
  APP_THEMES,
  PRESET_FX,
  readPresetEffectiveValues,
  normalizeAppTheme,
  loadThemeOverrides,
  saveThemeOverrides,
  clearThemeOverrides,
  applyThemeOverrides,
  type ThemeOverrides,
  type AppThemeId,
  type NsfwPref,
  type FeedSort,
  type SourceMix,
  type SettingsState,
  type MutedAccount,
} from '../utils/api';
import { INTEREST_CATEGORIES, MAX_INTERESTS } from '../utils/interests';
import { cacheInterests } from '../components/FeedColumn';

type SectionId = 'appearance' | 'moderation' | 'interests' | 'feed';

const SECTIONS: Array<{ id: SectionId; label: string; icon: string }> = [
  { id: 'appearance', label: 'Appearance', icon: '🎨' },
  { id: 'moderation', label: 'Moderation & content', icon: '🛡️' },
  { id: 'interests', label: 'Interests', icon: '⭐' },
  { id: 'feed', label: 'Feed & sources', icon: '📰' },
];

const NSFW_OPTIONS: Array<{ value: NsfwPref; label: string; desc: string }> = [
  { value: 'exclude', label: 'Exclude', desc: 'Hide NSFW content entirely' },
  { value: 'blur', label: 'Blur', desc: 'Show NSFW blurred behind a reveal' },
  { value: 'show', label: 'Show', desc: 'Show NSFW content normally' },
];

export default function SettingsScreen() {
  const [active, setActive] = useState<SectionId>('appearance');
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState('');

  // Appearance
  const [theme, setTheme] = useState<AppThemeId>('default');
  const [overrides, setOverrides] = useState<ThemeOverrides>(() => loadThemeOverrides());
  // Effective = override ?? active-preset value. Re-derived whenever the
  // theme or overrides change so the controls always display the EFFECTIVE
  // state (the preset's shipped values when the user has not overridden).
  const [presetVals, setPresetVals] = useState(() => readPresetEffectiveValues());
  const rederivePreset = useCallback(() => setPresetVals(readPresetEffectiveValues()), []);
  useEffect(() => { rederivePreset(); }, [theme, overrides, rederivePreset]);
  const effective = {
    fontScale: overrides.fontScale ?? 1,
    textColor: overrides.textColor ?? presetVals.textColor,
    accent: overrides.accent ?? presetVals.accent,
    bgColor: overrides.bgColor ?? presetVals.bgColor,
    lineWidth: overrides.lineWidth ?? presetVals.lineWidth,
    radius: overrides.radius ?? presetVals.radius,
    scanlines: overrides.scanlines ?? PRESET_FX[theme].scanlines,
    glow: overrides.glow ?? PRESET_FX[theme].glow,
  };

  // Moderation
  const [nsfwPref, setNsfwPref] = useState<NsfwPref>('exclude');
  const [muted, setMuted] = useState<MutedAccount[]>([]);
  const [loadingMuted, setLoadingMuted] = useState(false);
  const [manuallyApprovesFollowers, setManuallyApprovesFollowers] = useState(false);

  // Interests
  const [interests, setInterests] = useState<string[]>([]);
  const [expandedCat, setExpandedCat] = useState<string | null>(INTEREST_CATEGORIES[0]?.id || null);

  // Feed & sources
  const [sort, setSort] = useState<FeedSort>('new');
  const [sourceMix, setSourceMix] = useState<SourceMix>('all');

  // Per-section save status
  const [saving, setSaving] = useState<Record<SectionId, boolean>>({
    appearance: false, moderation: false, interests: false, feed: false,
  });
  const [sectionError, setSectionError] = useState<Record<SectionId, string>>({
    appearance: '', moderation: '', interests: '', feed: '',
  });

  const loadMuted = useCallback(async () => {
    setLoadingMuted(true);
    try {
      const res = await muteApi.list();
      setMuted(res.accounts || []);
    } catch {
      setMuted([]);
    } finally {
      setLoadingMuted(false);
    }
  }, []);

  // Load the settings blob once (account-stored source of truth) and hydrate
  // each section. Interests also mirror through the existing localStorage cache.
  useEffect(() => {
    let alive = true;
    (async () => {
      try {
        const s: SettingsState = await settingsApi.get();
        if (!alive) return;
        setTheme(normalizeAppTheme(s.theme));
        setNsfwPref(s.nsfw_pref ?? 'exclude');
        setManuallyApprovesFollowers(Boolean(s.manually_approves_followers));
        setInterests(Array.isArray(s.interests) ? s.interests : []);
        setSort(s.sort === 'popular' ? 'popular' : 'new');
        setSourceMix(s.source_mix === 'bluesky' || s.source_mix === 'mastodon' ? s.source_mix : 'all');
      } catch (e) {
        if (alive) setLoadError(apiErrorDisplay(e));
      } finally {
        if (alive) setLoading(false);
      }
    })();
    loadMuted();
    return () => { alive = false; };
  }, [loadMuted]);

  const setErr = (id: SectionId, msg: string) =>
    setSectionError((prev) => ({ ...prev, [id]: msg }));

  // ── Appearance ──
  const saveAppearance = async (next: AppThemeId) => {
    // Optimistic live apply; roll back to the last saved value on failure.
    const prev = theme;
    setTheme(next);
    applyAppTheme(next);
    window.dispatchEvent(new CustomEvent('bytescape:appThemeChanged', { detail: { theme: next } }));
    setSaving((s) => ({ ...s, appearance: true }));
    setErr('appearance', '');
    try {
      await settingsApi.updateAppearance(next);
    } catch (e) {
      setTheme(prev);
      applyAppTheme(prev);
      window.dispatchEvent(new CustomEvent('bytescape:appThemeChanged', { detail: { theme: prev } }));
      setErr('appearance', apiErrorDisplay(e));
    } finally {
      setSaving((s) => ({ ...s, appearance: false }));
    }
  };

  // ── Theme customization (user overrides layered on the preset) ──
  // Live-applied as the user tweaks; persisted to localStorage (no backend
  // JSON field for freeform visual overrides — no cross-device sync).
  const updateOverride = (patch: Partial<ThemeOverrides>) => {
    setOverrides((prev) => {
      const next = { ...prev, ...patch };
      // Drop undefined keys so reset-to-preset removes the inline var.
      for (const k of Object.keys(next) as Array<keyof ThemeOverrides>) {
        if (next[k] === undefined) delete next[k];
      }
      saveThemeOverrides(next);
      applyThemeOverrides(next);
      return next;
    });
  };

  const resetOverrideGroup = (keys: Array<keyof ThemeOverrides>) => {
    setOverrides((prev) => {
      const next = { ...prev };
      for (const k of keys) delete next[k];
      saveThemeOverrides(next);
      applyThemeOverrides(next);
      return next;
    });
  };

  const resetAllOverrides = () => {
    clearThemeOverrides();
    applyThemeOverrides({});
    setOverrides({});
  };

  // Apply stored overrides on mount (survives reload).
  useEffect(() => {
    applyThemeOverrides(loadThemeOverrides());
  }, []);

  const handleBgImage = (file: File | null) => {
    if (!file) return;
    if (file.size > 2 * 1024 * 1024) {
      setErr('appearance', 'Background image must be under 2MB.');
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      const url = String(reader.result);
      updateOverride({ bgImage: url });
    };
    reader.readAsDataURL(file);
  };

  // ── Moderation ──
  const saveModeration = async (next: NsfwPref) => {
    const prev = nsfwPref;
    setNsfwPref(next);
    setSaving((s) => ({ ...s, moderation: true }));
    setErr('moderation', '');
    try {
      await settingsApi.updateModeration(next);
    } catch (e) {
      setNsfwPref(prev);
      setErr('moderation', apiErrorDisplay(e));
    } finally {
      setSaving((s) => ({ ...s, moderation: false }));
    }
  };

  const savePrivacy = async (locked: boolean) => {
    const prev = manuallyApprovesFollowers;
    setManuallyApprovesFollowers(locked);
    setSaving((s) => ({ ...s, moderation: true }));
    setErr('moderation', '');
    try {
      await settingsApi.updatePrivacy(locked);
    } catch (e) {
      setManuallyApprovesFollowers(prev);
      setErr('moderation', apiErrorDisplay(e));
    } finally {
      setSaving((s) => ({ ...s, moderation: false }));
    }
  };

  const removeMuted = async (ma: MutedAccount) => {
    if (!ma.muted_did) return;
    try {
      await muteApi.unmute(ma.muted_did);
      setMuted((prev) => prev.filter((a) => a.id !== ma.id));
      window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
    } catch (e) {
      setErr('moderation', apiErrorDisplay(e));
    }
  };

  // ── Interests ──
  const toggleInterest = (id: string) => {
    setInterests((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id].slice(0, MAX_INTERESTS),
    );
    setErr('interests', '');
  };

  const saveInterests = async () => {
    const next = interests;
    setSaving((s) => ({ ...s, interests: true }));
    setErr('interests', '');
    try {
      await settingsApi.updateInterests(next);
      cacheInterests(next);
    } catch (e) {
      setErr('interests', apiErrorDisplay(e));
    } finally {
      setSaving((s) => ({ ...s, interests: false }));
    }
  };

  // ── Feed & sources ──
  const saveFeed = async (patch: { sort?: FeedSort; source_mix?: SourceMix }) => {
    const merged = { sort, source_mix: sourceMix, ...patch };
    if (patch.sort) setSort(patch.sort);
    if (patch.source_mix) setSourceMix(patch.source_mix);
    if (patch.sort) localStorage.setItem('bytescape_feed_sort', patch.sort);
    setSaving((s) => ({ ...s, feed: true }));
    setErr('feed', '');
    try {
      await settingsApi.updateFeed(patch);
    } catch (e) {
      if (patch.sort) setSort(sort);
      if (patch.source_mix) setSourceMix(sourceMix);
      setErr('feed', apiErrorDisplay(e));
    } finally {
      setSaving((s) => ({ ...s, feed: false }));
    }
  };

  // ── Section bodies (shared across all layout modes) ──
  const renderAppearance = () => (
    <div className="settings-section-body">
      <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 16 }}>
        Choose how Bytescape looks. Themes restyle the whole app and are saved to your account.
      </p>
      <div className="settings-theme-grid">
        {APP_THEMES.map((t) => (
          <button
            key={t.id}
            className={`settings-theme-card${theme === t.id ? ' selected' : ''}`}
            onClick={() => saveAppearance(t.id)}
            disabled={saving.appearance}
          >
            <div className="settings-theme-swatch">
              {t.swatch.map((c, i) => (
                <span key={i} style={{ background: c }} />
              ))}
            </div>
            <span className="settings-theme-label">{t.label}</span>
          </button>
        ))}
      </div>

      {/* ── Theme customization: user overrides layered on the preset ── */}
      <div className="settings-custom">
        <div className="settings-custom-head">
          <h3 className="settings-subhead" style={{ marginBottom: 0 }}>Customize</h3>
          <button className="btn btn-small" onClick={resetAllOverrides}>
            Reset to preset
          </button>
        </div>
        <p style={{ color: 'var(--text-muted)', fontSize: 12, marginBottom: 12 }}>
          Tweak the preset. Changes apply live. Saved on this device only (no cross-device sync).
        </p>

        {/* Font size */}
        <div className="settings-custom-row">
          <label>Font size</label>
          <input
            type="range"
            min={80}
            max={150}
            step={5}
            value={Math.round(effective.fontScale * 100)}
            onChange={(e) => updateOverride({ fontScale: Number(e.target.value) / 100 })}
          />
          <span className="settings-custom-val">{Math.round(effective.fontScale * 100)}%</span>
          <button className="btn btn-small" onClick={() => resetOverrideGroup(['fontScale'])}>↺</button>
        </div>

        {/* Font color */}
        <div className="settings-custom-row">
          <label>Text color</label>
          <input
            type="color"
            value={effective.textColor}
            onChange={(e) => updateOverride({ textColor: e.target.value })}
          />
          <button className="btn btn-small" onClick={() => resetOverrideGroup(['textColor'])}>↺</button>
        </div>

        {/* Accent color */}
        <div className="settings-custom-row">
          <label>Accent</label>
          <input
            type="color"
            value={effective.accent}
            onChange={(e) => updateOverride({ accent: e.target.value })}
          />
          <button className="btn btn-small" onClick={() => resetOverrideGroup(['accent'])}>↺</button>
        </div>

        {/* Background color */}
        <div className="settings-custom-row">
          <label>Background</label>
          <input
            type="color"
            value={effective.bgColor}
            onChange={(e) => updateOverride({ bgColor: e.target.value })}
          />
          <button className="btn btn-small" onClick={() => resetOverrideGroup(['bgColor'])}>↺</button>
        </div>

        {/* Line thickness */}
        <div className="settings-custom-row">
          <label>Line thickness</label>
          <input
            type="range"
            min={0}
            max={4}
            step={1}
            value={effective.lineWidth}
            onChange={(e) => updateOverride({ lineWidth: Number(e.target.value) })}
          />
          <span className="settings-custom-val">{effective.lineWidth}px</span>
          <button className="btn btn-small" onClick={() => resetOverrideGroup(['lineWidth'])}>↺</button>
        </div>

        {/* Corner curve */}
        <div className="settings-custom-row">
          <label>Corner curve</label>
          <input
            type="range"
            min={0}
            max={24}
            step={1}
            value={effective.radius}
            onChange={(e) => updateOverride({ radius: Number(e.target.value) })}
          />
          <span className="settings-custom-val">{effective.radius}px</span>
          <button className="btn btn-small" onClick={() => resetOverrideGroup(['radius'])}>↺</button>
        </div>

        {/* Effects */}
        <div className="settings-custom-row">
          <label>Scanlines</label>
          <button
            className={`settings-toggle${effective.scanlines ? ' on' : ''}`}
            onClick={() => updateOverride({ scanlines: !effective.scanlines })}
          >
            {effective.scanlines ? 'On' : 'Off'}
          </button>
          <button className="btn btn-small" onClick={() => resetOverrideGroup(['scanlines'])}>↺</button>
        </div>
        <div className="settings-custom-row">
          <label>Text glow</label>
          <button
            className={`settings-toggle${effective.glow ? ' on' : ''}`}
            onClick={() => updateOverride({ glow: !effective.glow })}
          >
            {effective.glow ? 'On' : 'Off'}
          </button>
          <button className="btn btn-small" onClick={() => resetOverrideGroup(['glow'])}>↺</button>
        </div>

        {/* Background image */}
        <div className="settings-custom-row">
          <label>Background image</label>
          <input
            type="file"
            accept="image/*"
            onChange={(e) => handleBgImage(e.target.files?.[0] ?? null)}
          />
          {overrides.bgImage && (
            <button className="btn btn-small" onClick={() => resetOverrideGroup(['bgImage'])}>Remove</button>
          )}
        </div>
      </div>

      {sectionError.appearance && <div className="error-text" style={{ marginTop: 10 }}>{sectionError.appearance}</div>}
    </div>
  );

  const renderModeration = () => (
    <div className="settings-section-body">
      <h3 className="settings-subhead">NSFW content</h3>
      <div className="settings-segmented" role="radiogroup" aria-label="NSFW preference">
        {NSFW_OPTIONS.map((opt) => (
          <button
            key={opt.value}
            role="radio"
            aria-checked={nsfwPref === opt.value}
            className={`settings-segment${nsfwPref === opt.value ? ' active' : ''}`}
            onClick={() => saveModeration(opt.value)}
            disabled={saving.moderation}
            title={opt.desc}
          >
            {opt.label}
          </button>
        ))}
      </div>
      <p style={{ color: 'var(--text-muted)', fontSize: 12, marginTop: 8 }}>
        {NSFW_OPTIONS.find((o) => o.value === nsfwPref)?.desc}
      </p>
      {sectionError.moderation && <div className="error-text" style={{ marginTop: 10 }}>{sectionError.moderation}</div>}

      <h3 className="settings-subhead" style={{ marginTop: 28 }}>Follow approvals</h3>
      <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 12 }}>
        When locked, new follows are held as requests you approve or deny. On the fediverse this
        is enforced (your actor advertises <code>manuallyApprovesFollowers</code>); on Bluesky the
        AT Protocol has no locked accounts, so requests there are UI-only and not enforceable on
        the network.
      </p>
      <div className="settings-segmented" role="radiogroup" aria-label="Follow approval">
        <button
          role="radio"
          aria-checked={!manuallyApprovesFollowers}
          className={`settings-segment${!manuallyApprovesFollowers ? ' active' : ''}`}
          onClick={() => savePrivacy(false)}
          disabled={saving.moderation}
        >
          Open (auto-accept)
        </button>
        <button
          role="radio"
          aria-checked={manuallyApprovesFollowers}
          className={`settings-segment${manuallyApprovesFollowers ? ' active' : ''}`}
          onClick={() => savePrivacy(true)}
          disabled={saving.moderation}
        >
          Locked (approve requests)
        </button>
      </div>

      <h3 className="settings-subhead" style={{ marginTop: 28 }}>Muted & blocked accounts</h3>
      {loadingMuted ? (
        <p style={{ color: 'var(--text-muted)', fontSize: 12 }}>Loading...</p>
      ) : muted.length === 0 ? (
        <p style={{ color: 'var(--text-muted)', fontSize: 12 }}>No muted or blocked accounts.</p>
      ) : (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
          {muted.map((ma) => (
            <div key={ma.id} className="settings-muted-row">
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ fontSize: 13, color: 'var(--text-primary)', fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {ma.muted_handle || ma.muted_did || 'Unknown'}
                </div>
                <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                  {ma.muted_type === 'block' ? 'Blocked' : 'Muted'} · {new Date(ma.muted_at).toLocaleDateString()}
                </div>
              </div>
              <button className="btn" onClick={() => removeMuted(ma)} style={{ fontSize: 11, padding: '4px 10px' }}>
                {ma.muted_type === 'block' ? 'Unblock' : 'Unmute'}
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );

  const renderInterests = () => (
    <div className="settings-section-body">
      <p style={{ color: 'var(--text-muted)', fontSize: 13, marginBottom: 16 }}>
        Pick the topics you want in your feed. Changes apply across your account and devices.
      </p>
      <div>
        {INTEREST_CATEGORIES.map((cat) => (
          <div key={cat.id} style={{ marginBottom: 4 }}>
            <div
              onClick={() => setExpandedCat(expandedCat === cat.id ? null : cat.id)}
              className="settings-interest-cat"
            >
              <span style={{ fontFamily: 'var(--font-retro)', fontSize: 14, flex: 1 }}>{cat.label}</span>
              <span style={{ color: 'var(--text-muted)', fontSize: 12 }}>
                {interests.filter((id) => cat.interests.some((i) => i.id === id)).length}/{cat.interests.length}
              </span>
              <span style={{ color: 'var(--text-muted)', fontSize: 10, transform: expandedCat === cat.id ? 'rotate(90deg)' : 'none', transition: 'transform 0.2s' }}>▶</span>
            </div>
            {expandedCat === cat.id && (
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, padding: '8px 12px' }}>
                {cat.interests.map((interest) => {
                  const isSelected = interests.includes(interest.id);
                  return (
                    <span
                      key={interest.id}
                      onClick={() => toggleInterest(interest.id)}
                      className={`chip ${isSelected ? 'selected' : ''}`}
                      style={{ cursor: 'pointer' }}
                    >
                      {interest.emoji} {interest.label}
                    </span>
                  );
                })}
              </div>
            )}
          </div>
        ))}
      </div>
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginTop: 16, borderTop: '1px solid var(--border-dim)', paddingTop: 12 }}>
        <span style={{ color: 'var(--text-muted)', fontSize: 12 }}>{interests.length} of {MAX_INTERESTS} selected</span>
        <button className="btn" onClick={saveInterests} disabled={saving.interests}>
          {saving.interests ? 'Saving...' : 'Save interests'}
        </button>
      </div>
      {sectionError.interests && <div className="error-text" style={{ marginTop: 10 }}>{sectionError.interests}</div>}
    </div>
  );

  const renderFeed = () => (
    <div className="settings-section-body">
      <h3 className="settings-subhead">Default sort</h3>
      <div className="settings-segmented" role="radiogroup" aria-label="Default feed sort">
        {([['new', 'New'], ['popular', 'Popular']] as Array<[FeedSort, string]>).map(([value, label]) => (
          <button
            key={value}
            role="radio"
            aria-checked={sort === value}
            className={`settings-segment${sort === value ? ' active' : ''}`}
            onClick={() => saveFeed({ sort: value })}
            disabled={saving.feed}
          >
            {label}
          </button>
        ))}
      </div>

      <h3 className="settings-subhead" style={{ marginTop: 28 }}>Source mix</h3>
      <div className="settings-segmented" role="radiogroup" aria-label="Source mix">
        {([['all', 'All'], ['bluesky', 'Bluesky'], ['mastodon', 'Mastodon']] as Array<[SourceMix, string]>).map(([value, label]) => (
          <button
            key={value}
            role="radio"
            aria-checked={sourceMix === value}
            className={`settings-segment${sourceMix === value ? ' active' : ''}`}
            onClick={() => saveFeed({ source_mix: value })}
            disabled={saving.feed}
          >
            {label}
          </button>
        ))}
      </div>
      <p style={{ color: 'var(--text-muted)', fontSize: 12, marginTop: 8 }}>
        Controls which sources feed your stream by default.
      </p>
      {sectionError.feed && <div className="error-text" style={{ marginTop: 10 }}>{sectionError.feed}</div>}
    </div>
  );

  const sectionBody: Record<SectionId, () => ReactElement> = {
    appearance: renderAppearance,
    moderation: renderModeration,
    interests: renderInterests,
    feed: renderFeed,
  };

  if (loading) {
    return <div className="screen settings-screen"><div className="settings-body"><div className="empty-feed"><p>Loading...</p></div></div></div>;
  }

  return (
    <div className="screen settings-screen">
      {/* Top horizontal tab bar — sticky, scrollable if 4 tabs don't fit. */}
      <div className="settings-topbar">
        <div className="settings-topbar-inner">
          {SECTIONS.map((s) => (
            <button
              key={s.id}
              className={`settings-top-tab${active === s.id ? ' active' : ''}`}
              onClick={() => setActive(s.id)}
            >
              <span className="settings-top-tab-icon">{s.icon}</span>
              <span className="settings-top-tab-label">{s.label}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="settings-body">
        {loadError && <div className="error-text" style={{ margin: '8px 0' }}>{loadError}</div>}
        <h2 className="section-title">{SECTIONS.find((s) => s.id === active)?.label}</h2>
        {sectionBody[active]()}
      </div>
    </div>
  );
}
