import { useState } from 'react';
import PostCard from './PostCard';
import { groupsApi, type FeedPost, type GroupRef } from '../utils/api';

/**
 * Group post card (Lemmy/PieFed community post over ActivityPub) — the group
 * chrome around the shared `<PostCard>`.
 *
 * Owner model: "largely like a normal post, just with a header and different
 * interaction system." The header carries the community identity (name +
 * instance) with a Follow control; the community name navigates to the
 * Bytescape-native community page. Votes are NOT a bespoke widget — they
 * render as 👍/👎 reaction chips through the standard PostCard reaction row
 * (fed by `post.reaction_counts`, which the backend folds from the federated
 * upvote/downvote counts). Body/media/reactions/comments all come from
 * `<PostCard>` (no second convention).
 */
export default function GroupPostCard({
  post,
  group,
  currentUserHandle,
  onFollowChange,
}: {
  post: FeedPost;
  group: GroupRef;
  currentUserHandle?: string;
  onFollowChange?: (following: boolean) => void;
}) {
  const [following, setFollowing] = useState(false);
  const [followBusy, setFollowBusy] = useState(false);

  const toggleFollow = async (e: React.MouseEvent) => {
    e.stopPropagation();
    if (followBusy) return;
    setFollowBusy(true);
    try {
      const resp = following
        ? await groupsApi.unfollow(group.actor_id)
        : await groupsApi.follow(group.actor_id, group.title || group.name);
      setFollowing(resp.following);
      onFollowChange?.(resp.following);
    } catch {
      /* best-effort follow */
    } finally {
      setFollowBusy(false);
    }
  };

  // Community name → Bytescape-native community page.
  const openCommunity = (e: React.MouseEvent) => {
    e.stopPropagation();
    window.dispatchEvent(
      new CustomEvent('bytescape:viewCommunity', { detail: { actorId: group.actor_id } }),
    );
  };

  return (
    <div className="group-post-card">
      {/* Group header — community identity + Follow control. */}
      <div className="group-post-header">
        <div className="group-post-header-main">
          <button className="group-post-name group-link" onClick={openCommunity} title="Open community">
            {group.title || group.name}
          </button>
          <span className="group-post-instance">c/{group.name}@{group.instance}</span>
          {group.nsfw && <span className="group-post-nsfw" title="NSFW community">NSFW</span>}
        </div>
        <button
          className={`btn group-follow-btn${following ? ' following' : ''}`}
          onClick={toggleFollow}
          disabled={followBusy}
          title={following ? 'Unfollow this group' : 'Follow this group'}
        >
          {following ? '✓ Following' : '+ Follow'}
        </button>
      </div>

      {/* Body + reactions (incl. 👍/👎 vote chips) + comments — the shared
          PostCard, so a group post is "largely like a normal post." */}
      <PostCard post={post} currentUserHandle={currentUserHandle} />
    </div>
  );
}
