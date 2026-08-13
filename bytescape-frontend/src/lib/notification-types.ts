/** Notification types (FR-25) for the Bytescape notification system. */
export type NotificationType =
  | "like"
  | "repost"
  | "follow"
  | "reply"
  | "mention"
  | "profile_comment"
  | "event_rsvp"
  | "event_comment"
  | "chat_message";

export interface NotificationItem {
  id: string;
  type: NotificationType;
  actor_did: string;
  actor_handle: string | null;
  actor_display_name: string | null;
  actor_avatar_url: string | null;
  subject_uri: string | null;
  subject_text: string | null;
  read: boolean;
  created_at: string;
}

export interface NotificationsResponse {
  notifications: NotificationItem[];
  cursor: string | null;
  has_more: boolean;
}

export interface UnreadCountResponse {
  count: number;
}

/** Icon + label for each notification type. */
export const NOTIFICATION_TYPE_META: Record<NotificationType, { icon: string; label: string }> = {
  like: { icon: "❤️", label: "liked your post" },
  repost: { icon: "🔁", label: "reposted your post" },
  follow: { icon: "👤", label: "followed you" },
  reply: { icon: "💬", label: "replied to your post" },
  mention: { icon: "@", label: "mentioned you" },
  profile_comment: { icon: "📝", label: "commented on your profile" },
  event_rsvp: { icon: "📅", label: "RSVP'd to your event" },
  event_comment: { icon: "📅", label: "commented on your event" },
  chat_message: { icon: "💬", label: "sent a group chat message" },
};

/** Filter label map including "all". */
export const NOTIFICATION_FILTERS: { id: NotificationType | "all"; icon: string; label: string }[] = [
  { id: "all", icon: "🔔", label: "All" },
  { id: "like", icon: "❤️", label: "Likes" },
  { id: "repost", icon: "🔁", label: "Reposts" },
  { id: "follow", icon: "👤", label: "Follows" },
  { id: "reply", icon: "💬", label: "Replies" },
  { id: "mention", icon: "@", label: "Mentions" },
  { id: "profile_comment", icon: "📝", label: "Comments" },
  { id: "chat_message", icon: "💬", label: "Group chat" },
];
