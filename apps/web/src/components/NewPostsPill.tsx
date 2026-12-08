/**
 * The floating "N new posts" affordance over the feed column.
 *
 * Renders nothing while the count is zero, so an idle feed shows no chip
 * regardless of how the buffers were drained (ack, refresh, or scroll flush).
 */
interface Props {
  /** Posts waiting above the current top (held + pending). */
  count: number;
  sortMode: string;
  /** Ack: scroll to the top, commit the baseline, then insert or refresh. */
  onActivate: () => void;
}

export default function NewPostsPill({ count, sortMode, onActivate }: Props) {
  if (count <= 0) return null;
  return (
    <button
      className="feed-new-posts-pill"
      onClick={onActivate}
      title={sortMode === 'new' ? 'Insert the new posts at the top' : 'Refresh and re-rank the feed'}
    >
      ⬆ {count} new post{count === 1 ? '' : 's'}
    </button>
  );
}
