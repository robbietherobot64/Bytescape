export interface Interest {
  id: string;
  label: string;
  emoji: string;
}

export interface InterestCategory {
  id: string;
  label: string;
  interests: Interest[];
}

export const INTEREST_CATEGORIES: InterestCategory[] = [
  {
    id: 'animals',
    label: 'Animals & Pets',
    interests: [
      { id: 'cats', label: 'Cats', emoji: '🐱' },
      { id: 'dogs', label: 'Dogs', emoji: '🐶' },
      { id: 'wildlife', label: 'Wildlife', emoji: '🦊' },
      { id: 'birds', label: 'Birds', emoji: '🐦' },
    ],
  },
  {
    id: 'arts',
    label: 'Arts & Culture',
    interests: [
      { id: 'photography', label: 'Photography', emoji: '📷' },
      { id: 'art', label: 'Art & Illustration', emoji: '🎨' },
      { id: 'writing', label: 'Writing & Poetry', emoji: '📝' },
      { id: 'history', label: 'History', emoji: '📜' },
      { id: 'movies', label: 'Movies & Film', emoji: '🎬' },
      { id: 'books', label: 'Books & Literature', emoji: '📚' },
    ],
  },
  {
    id: 'gaming',
    label: 'Gaming',
    interests: [
      { id: 'gaming', label: 'Gaming', emoji: '🎮' },
      { id: 'retrogaming', label: 'Retro Gaming', emoji: '🕹️' },
      { id: 'tabletop', label: 'Tabletop Games', emoji: '🎲' },
      { id: 'rpgs', label: 'RPGs & D&D', emoji: '⚔️' },
    ],
  },
  {
    id: 'music',
    label: 'Music',
    interests: [
      { id: 'music', label: 'General Music', emoji: '🎵' },
      { id: 'indie', label: 'Indie & Alternative', emoji: '🎸' },
      { id: 'electronic', label: 'Electronic', emoji: '🎛️' },
      { id: 'jazz', label: 'Jazz & Blues', emoji: '🎷' },
      { id: 'classical', label: 'Classical', emoji: '🎻' },
      { id: 'hiphop', label: 'Hip-Hop & R&B', emoji: '🎤' },
      { id: 'metal', label: 'Metal & Punk', emoji: '🤘' },
    ],
  },
  {
    id: 'news',
    label: 'News & Politics',
    interests: [
      { id: 'news', label: 'General News', emoji: '📰' },
      { id: 'technews', label: 'Tech News', emoji: '💻' },
      { id: 'worldnews', label: 'World News', emoji: '🌍' },
      { id: 'climate', label: 'Climate & Environment', emoji: '🌱' },
      { id: 'science', label: 'Science', emoji: '🔬' },
    ],
  },
  {
    id: 'tech',
    label: 'Technology',
    interests: [
      { id: 'opensource', label: 'Open Source', emoji: '📂' },
      { id: 'programming', label: 'Programming', emoji: '💻' },
      { id: 'webdev', label: 'Web Development', emoji: '🌐' },
      { id: 'devops', label: 'DevOps & Linux', emoji: '⚙️' },
      { id: 'ai', label: 'AI & Machine Learning', emoji: '🤖' },
      { id: 'cybersecurity', label: 'Cybersecurity', emoji: '🔒' },
      { id: 'fediverse', label: 'Fediverse & ActivityPub', emoji: '🔄' },
    ],
  },
  {
    id: 'sports',
    label: 'Sports & Fitness',
    interests: [
      { id: 'sports', label: 'General Sports', emoji: '⚽' },
      { id: 'basketball', label: 'Basketball', emoji: '🏀' },
      { id: 'football', label: 'Football (Soccer)', emoji: '⚽' },
      { id: 'running', label: 'Running', emoji: '🏃' },
      { id: 'cycling', label: 'Cycling', emoji: '🚴' },
      { id: 'climbing', label: 'Climbing', emoji: '🧗' },
    ],
  },
  {
    id: 'lifestyle',
    label: 'Lifestyle',
    interests: [
      { id: 'food', label: 'Food & Cooking', emoji: '🍳' },
      { id: 'travel', label: 'Travel', emoji: '✈️' },
      { id: 'fashion', label: 'Fashion', emoji: '👗' },
      { id: 'gardening', label: 'Gardening', emoji: '🌻' },
      { id: 'diy', label: 'DIY & Crafts', emoji: '🔨' },
      { id: 'parenting', label: 'Parenting', emoji: '👶' },
      { id: 'mentalhealth', label: 'Mental Health', emoji: '🧠' },
    ],
  },
  {
    id: 'communities',
    label: 'Communities & Identity',
    interests: [
      { id: 'lgbtq', label: 'LGBTQ+', emoji: '🏳️‍🌈' },
      { id: 'disability', label: 'Disability & Accessibility', emoji: '♿' },
      { id: 'neurodiversity', label: 'Neurodiversity', emoji: '🧩' },
    ],
  },
  {
    id: 'humor',
    label: 'Humor & Fun',
    interests: [
      { id: 'memes', label: 'Memes', emoji: '😂' },
      { id: 'comics', label: 'Comics', emoji: '💬' },
      { id: 'animalsfunny', label: 'Funny Animals', emoji: '🐕' },
    ],
  },
];

export function getTotalInterestCount(): number {
  return INTEREST_CATEGORIES.reduce((sum, cat) => sum + cat.interests.length, 0);
}
