/**
 * ProfileHeader — the default header widget body (spec 4.3).
 * Banner with overlapping avatar, display name, handle, bio, detail chips
 * (driven by custom_profile_fields), stats row, primary actions.
 * Follow button renders on all viewports (v1 desktop gap fixed).
 * Mute/unmute button (FR-26 / BYTES-61) shown for non-own profiles.
 */
import { useEffect, useState } from "react";
import type { Profile } from "../../lib/profile-types";
import { avatarInitial, displayHandle, formatCount } from "../../lib/format";
import { checkMuted, muteAccount, unmuteAccount } from "../../lib/mutes-api";
import { showToast } from "../shared/Toast";

interface Props {
  profile: Profile;
  isOwn: boolean;
  isFollowing: boolean;
  editMode: boolean;
  onEditProfile: () => void;
  onFollow: () => void;
  onOpenSections: () => void;
}

/** Age from a birthday string (YYYY-MM-DD or MM-DD). */
export function ageFromBirthday(birthday: string): number | null {
  const m = birthday.match(/^(\d{4})-(\d{2})-(\d{2})$/);
  if (!m) return null;
  const year = Number(m[1]);
  const month = Number(m[2]);
  const day = Number(m[3]);
  if (year < 1900 || year > new Date().getFullYear()) return null;
  const now = new Date();
  let age = now.getFullYear() - year;
  const before = now.getMonth() + 1 < month || (now.getMonth() + 1 === month && now.getDate() < day);
  if (before) age -= 1;
  return age;
}

export function ProfileHeader({ profile, isOwn, isFollowing, editMode, onEditProfile, onFollow, onOpenSections }: Props) {
  const [followLoading, setFollowLoading] = useState(false);
  const [isMuted, setIsMuted] = useState(false);
  const [muteBusy, setMuteBusy] = useState(false);
  const fields = profile.custom_profile_fields ?? [];

  // Check mute status when viewing another user's profile.
  useEffect(() => {
    if (isOwn || !profile.did) { setIsMuted(false); return; }
    let cancelled = false;
    checkMuted(profile.did)
      .then((r) => { if (!cancelled) setIsMuted(r.muted); })
      .catch(() => {});
    return () => { cancelled = true; };
  }, [isOwn, profile.did]);

  const chips: { icon: string; text: string }[] = [];
  if (profile.location) chips.push({ icon: "📍", text: profile.location });
  if (profile.birthday) {
    const age = ageFromBirthday(profile.birthday);
    chips.push({ icon: "🎂", text: age !== null ? `${profile.birthday} (${age})` : profile.birthday });
  }
  const occupation = fields.find((f) => f.key === "occupation");
  if (occupation?.value) chips.push({ icon: "💼", text: occupation.value });
  const relationship = fields.find((f) => f.key === "relationship");
  if (relationship?.value) chips.push({ icon: "❤️", text: relationship.value });
  if (profile.pronouns) chips.push({ icon: "🏷️", text: profile.pronouns });
  if (profile.website) chips.push({ icon: "🔗", text: profile.website });
  if (profile.interests.length > 0) chips.push({ icon: "⭐", text: profile.interests.slice(0, 3).join(", ") });

  const handleFollow = async () => {
    if (followLoading) return;
    setFollowLoading(true);
    try {
      await onFollow();
    } finally {
      setFollowLoading(false);
    }
  };

  const handleMuteToggle = async () => {
    if (muteBusy || !profile.did) return;
    setMuteBusy(true);
    try {
      if (isMuted) {
        await unmuteAccount(profile.did);
        setIsMuted(false);
        showToast("Account unmuted");
      } else {
        await muteAccount(profile.did);
        setIsMuted(true);
        showToast("Account muted — their posts are hidden from your feed");
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : "Failed to update mute", "error");
    } finally {
      setMuteBusy(false);
    }
  };

  return (
    <div className="profile-header">
      {profile.header_url ? (
        <div className="ph-banner">
          <img src={profile.header_url} alt="Profile banner" />
        </div>
      ) : (
        <div className="ph-banner ph-banner-empty" />
      )}

      <div className="ph-identity">
        <div className="ph-avatar-wrap">
          {profile.avatar_url ? (
            <img className="ph-avatar" src={profile.avatar_url} alt={profile.display_name ?? profile.username} />
          ) : (
            <div className="ph-avatar ph-avatar-fallback">
              {avatarInitial(profile.username, profile.display_name ?? undefined)}
            </div>
          )}
        </div>

        <div className="ph-info">
          <div className="ph-name-row">
            <span className="ph-name">{profile.display_name || profile.username}</span>
            <span className={`ph-badge badge-${profile.user_type}`} title={profile.user_type === "bluesky" ? "Bluesky-hosted account" : "Bytescape-hosted account"}>
              {profile.user_type === "bluesky" ? "🦋 bluesky" : "📦 bytescape"}
            </span>
          </div>
          <div className="ph-handle">{displayHandle(profile.username)}</div>
          {profile.bio && <div className="ph-bio">{profile.bio}</div>}
          {chips.length > 0 && (
            <div className="ph-chips">
              {chips.map((c, i) => (
                <span className="ph-chip" key={i}>{c.icon} {c.text}</span>
              ))}
            </div>
          )}
        </div>

        <div className="ph-actions">
          {isOwn ? (
            <>
              <button className="ph-edit-btn" onClick={onEditProfile} data-tour="edit-profile" aria-label="Edit profile">
                ✏️ Edit
              </button>
              {editMode && (
                <button className="ph-sections-btn" onClick={onOpenSections} aria-label="Configure header sections">
                  📝 Sections
                </button>
              )}
            </>
          ) : (
            <div className="ph-other-actions">
              <button
                className={`ph-follow-btn${isFollowing ? " following" : ""}`}
                onClick={handleFollow}
                disabled={followLoading}
                aria-label={isFollowing ? "Unfollow" : "Follow"}
              >
                {followLoading ? "..." : isFollowing ? "Following" : "Follow"}
              </button>
              <button
                className={`ph-mute-btn${isMuted ? " muted" : ""}`}
                onClick={handleMuteToggle}
                disabled={muteBusy}
                aria-label={isMuted ? "Unmute" : "Mute"}
                title={isMuted ? "Unmute this account" : "Mute this account — hide their posts from your feed"}
              >
                {muteBusy ? "…" : isMuted ? "🔇 Muted" : "🔇"}
              </button>
            </div>
          )}
        </div>
      </div>

      <div className="ph-stats">
        <div className="ph-stat">
          <span className="ph-stat-num">{formatCount(profile.stats.posts)}</span>
          <span className="ph-stat-label">posts</span>
        </div>
        <div className="ph-stat">
          <span className="ph-stat-num">{formatCount(profile.stats.followers)}</span>
          <span className="ph-stat-label">followers</span>
        </div>
        <div className="ph-stat">
          <span className="ph-stat-num">{formatCount(profile.stats.following)}</span>
          <span className="ph-stat-label">following</span>
        </div>
      </div>
    </div>
  );
}
