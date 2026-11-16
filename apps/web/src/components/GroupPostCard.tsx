import { useState } from 'react';
import PostCard from './PostCard';
import { groupsApi, type FeedPost, type GroupRef, type GroupPostCounts } from '../utils/api';

/**
 * Group post card (Lemmy/PieFed community post over ActivityPub) — design D2/D8.
 *
 * "Largely like a normal post, just with a header and different interaction
 * system": the group header (name + instance + follow control) and the
 * upvote/downvote RATIO with vote buttons sit above the shared `<PostCard>`,
 * which supplies the body/media/reactions/comments for free (no second
 * convention). The vote buttons are real federated ActivityPub `Like`/`Dislike`
 * (signed AP POST) — never local-only state presented as federated. The ratio
 * is the ingested `upvotes ÷ total`; a user's own vote lights the buttons from
 * the server's standing-vote read-back.
 */
export default function GroupPostCard({
  post,
  group,
  counts,
  currentUserHandle,
  onFollowChange,
}: {
  post: FeedPost;
  group: GroupRef;
  counts?: GroupPostCounts;
  currentUserHandle?: string;
  onFollowChange?: (following: boolean) => void;
}) {
  const [following, setFollowing] = useState(false);
  const [followBusy, setFollowBusy] = useState(false);
  const [localCounts, setLocalCounts] = useState<GroupPostCounts>(
    counts ?? {
      upvotes: 0,
      downvotes: 0,
      comments: post.replies_count || 0,
      ratio: null,
      my_vote: null,
    },
  );
  const [voteBusy, setVoteBusy] = useState(false);

  const toggleFollow = async () => {
    if (followBusy) return;
    setFollowBusy(true);
    try {
      const resp = following
        ? await groupsApi.unfollow(group.actor_id)
        : await groupsApi.follow(group.actor_id, group.title || group.name);
      setFollowing(resp.following);
      onFollowChange?.(resp.following);
      // Honest hint when the follow could not be federated (no AP actor yet).
      if (resp.following && !resp.federated) {
        toast('Following locally — no ActivityPub identity on this account yet, so the group was not notified.');
      }
    } catch {
      toast('Could not update the follow — please try again.');
    } finally {
      setFollowBusy(false);
    }
  };

  const castVote = async (vote: 'up' | 'down' | 'clear') => {
    if (voteBusy) return;
    setVoteBusy(true);
    try {
      const resp = await groupsApi.vote(post.id, vote);
      setLocalCounts((c) => ({
        ...c,
        upvotes: resp.upvotes,
        downvotes: resp.downvotes,
        ratio: resp.ratio,
        my_vote: resp.my_vote,
      }));
    } catch {
      toast('Vote could not be sent to the fediverse — please try again.');
    } finally {
      setVoteBusy(false);
    }
  };

  const ratioLabel = localCounts.ratio === null ? '—' : `${Math.round(localCounts.ratio * 100)}%`;
  const totalVotes = localCounts.upvotes + localCounts.downvotes;

  return (
    <div className="group-post-card">
      {/* Group header — name + instance + follow control (design D8). */}
      <div className="group-post-header">
        <div className="group-post-header-main">
          <span className="group-post-name">
            {group.title || group.name}
          </span>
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

      {/* Body + reactions + comments — the shared PostCard (no second convention). */}
      <PostCard post={post} currentUserHandle={currentUserHandle} />

      {/* Vote system — ratio + up/down buttons (design D2/D3). */}
      <div className="group-vote-row">
        <button
          className={`group-vote-btn up${localCounts.my_vote === 'up' ? ' active' : ''}`}
          onClick={() => castVote(localCounts.my_vote === 'up' ? 'clear' : 'up')}
          disabled={voteBusy}
          title="Upvote (sends a federated Like)"
          aria-label="Upvote"
        >
          ▲
        </button>
        <span className="group-vote-ratio" title={`${localCounts.upvotes} up · ${localCounts.downvotes} down · ${totalVotes} total`}>
          {ratioLabel}
          <span className="group-vote-count">{localCounts.upvotes}/{totalVotes}</span>
        </span>
        <button
          className={`group-vote-btn down${localCounts.my_vote === 'down' ? ' active' : ''}`}
          onClick={() => castVote(localCounts.my_vote === 'down' ? 'clear' : 'down')}
          disabled={voteBusy}
          title="Downvote (sends a federated Dislike)"
          aria-label="Downvote"
        >
          ▼
        </button>
      </div>
    </div>
  );
}

function toast(message: string) {
  const el = document.createElement('div');
  el.textContent = message;
  el.style.cssText =
    'position:fixed;bottom:20px;left:50%;transform:translateX(-50%);background:#333;color:#fff;padding:10px 20px;border-radius:8px;z-index:9999;font-size:14px;max-width:90vw;';
  document.body.appendChild(el);
  setTimeout(() => el.remove(), 6000);
}
