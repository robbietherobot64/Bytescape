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

/** How many interests a user may select. Each pick subscribes the topic's
 *  generator feed + hashtags, so the cap bounds feed and subscription cost. */
export const MAX_INTERESTS = 50;

// The catalog mirrors the server topic vocabulary (feedgen.rs TOPICS): an
// interest IS a topic — ids are topic rkeys, except five legacy picker ids
// that resolve through INTEREST_ALIASES (retrogaming, hiphop, technews,
// opensource, mentalhealth). Never rename an id: saved interests and
// subscriptions reference these strings.
export const INTEREST_CATEGORIES: InterestCategory[] = [
  {
    id: 'animals',
    label: 'Animals & Pets',
    interests: [
      { id: 'cats', label: 'Cats', emoji: '🐱' },
      { id: 'dogs', label: 'Dogs', emoji: '🐶' },
      { id: 'birds', label: 'Birds', emoji: '🐦' },
      { id: 'wildlife', label: 'Wildlife', emoji: '🦊' },
      { id: 'fish', label: 'Fish & Fishing', emoji: '🐟' },
      { id: 'aquariums', label: 'Aquariums', emoji: '🐠' },
      { id: 'marine-life', label: 'Marine Life', emoji: '🌊' },
      { id: 'dolphins', label: 'Dolphins', emoji: '🐬' },
      { id: 'whales', label: 'Whales', emoji: '🐋' },
      { id: 'horses', label: 'Horses', emoji: '🐴' },
      { id: 'farm-animals', label: 'Farm Animals', emoji: '🐄' },
      { id: 'rats', label: 'Rats', emoji: '🐀' },
      { id: 'hamsters', label: 'Hamsters', emoji: '🐹' },
      { id: 'guinea-pigs', label: 'Guinea Pigs', emoji: '🐾' },
      { id: 'spiders', label: 'Spiders', emoji: '🕷️' },
      { id: 'reptiles', label: 'Reptiles', emoji: '🦎' },
      { id: 'snakes', label: 'Snakes', emoji: '🐍' },
    ],
  },
  {
    id: 'arts',
    label: 'Arts & Culture',
    interests: [
      { id: 'photography', label: 'Photography', emoji: '📷' },
      { id: 'art', label: 'Art & Illustration', emoji: '🎨' },
      { id: 'writing', label: 'Writing & Poetry', emoji: '📝' },
      { id: 'books', label: 'Books & Literature', emoji: '📚' },
      { id: 'movies', label: 'Movies & Film', emoji: '🎬' },
      { id: 'history', label: 'History', emoji: '📜' },
      { id: 'theater', label: 'Theater & Musicals', emoji: '🎭' },
      { id: 'dance', label: 'Dance', emoji: '💃' },
      { id: 'opera', label: 'Opera', emoji: '🎼' },
      { id: 'architecture', label: 'Architecture', emoji: '🏛️' },
      { id: 'anime', label: 'Anime', emoji: '⛩️' },
      { id: 'manga', label: 'Manga', emoji: '📖' },
      { id: 'cartoons', label: 'Cartoons & Animation', emoji: '🎞️' },
      { id: 'sci-fi', label: 'Sci-Fi', emoji: '🚀' },
      { id: 'fantasy', label: 'Fantasy', emoji: '🐉' },
      { id: 'horror', label: 'Horror', emoji: '👻' },
      { id: 'cosplay', label: 'Cosplay', emoji: '🦸' },
    ],
  },
  {
    id: 'music',
    label: 'Music',
    interests: [
      { id: 'music', label: 'General Music', emoji: '🎵' },
      { id: 'rock', label: 'Rock', emoji: '🎸' },
      { id: 'punk', label: 'Punk', emoji: '🧷' },
      { id: 'ska', label: 'Ska', emoji: '🎺' },
      { id: 'hardcore', label: 'Hardcore', emoji: '💥' },
      { id: 'metal', label: 'Metal', emoji: '🤘' },
      { id: 'death-metal', label: 'Death Metal', emoji: '💀' },
      { id: 'black-metal', label: 'Black Metal', emoji: '🖤' },
      { id: 'doom', label: 'Doom', emoji: '🕯️' },
      { id: 'thrash', label: 'Thrash', emoji: '⚡' },
      { id: 'prog-metal', label: 'Prog Metal', emoji: '🌀' },
      { id: 'metalcore', label: 'Metalcore', emoji: '🔗' },
      { id: 'post-hardcore', label: 'Post-Hardcore', emoji: '🩹' },
      { id: 'emo', label: 'Emo', emoji: '🖤' },
      { id: 'pop-punk', label: 'Pop Punk', emoji: '💿' },
      { id: 'indie', label: 'Indie', emoji: '🪕' },
      { id: 'shoegaze', label: 'Shoegaze', emoji: '🌫️' },
      { id: 'post-punk', label: 'Post-Punk', emoji: '🧥' },
      { id: 'new-wave', label: 'New Wave', emoji: '🌊' },
      { id: 'synthwave', label: 'Synthwave', emoji: '🌆' },
      { id: 'darkwave', label: 'Darkwave', emoji: '🌑' },
      { id: 'goth', label: 'Goth', emoji: '🦇' },
      { id: 'industrial', label: 'Industrial', emoji: '⚙️' },
      { id: 'grunge', label: 'Grunge', emoji: '🪵' },
      { id: 'garage', label: 'Garage Rock', emoji: '🚗' },
      { id: 'psych-rock', label: 'Psych Rock', emoji: '🍄' },
      { id: 'folk-punk', label: 'Folk Punk', emoji: '🪗' },
      { id: 'rockabilly', label: 'Rockabilly', emoji: '🎸' },
      { id: 'jazz', label: 'Jazz', emoji: '🎷' },
      { id: 'blues', label: 'Blues', emoji: '🎙️' },
      { id: 'soul', label: 'Soul', emoji: '✨' },
      { id: 'funk', label: 'Funk', emoji: '🕺' },
      { id: 'disco', label: 'Disco', emoji: '🪩' },
      { id: 'house', label: 'House', emoji: '🏠' },
      { id: 'techno', label: 'Techno', emoji: '🔋' },
      { id: 'edm', label: 'EDM', emoji: '🎧' },
      { id: 'dnb', label: 'Drum & Bass', emoji: '🥁' },
      { id: 'dubstep', label: 'Dubstep', emoji: '🔊' },
      { id: 'electronic', label: 'Electronic', emoji: '🎛️' },
      { id: 'hiphop', label: 'Hip-Hop', emoji: '🎤' },
      { id: 'rnb', label: 'R&B', emoji: '🎙️' },
      { id: 'pop', label: 'Pop', emoji: '🎶' },
      { id: 'hyperpop', label: 'Hyperpop', emoji: '🍬' },
      { id: 'k-pop', label: 'K-Pop', emoji: '🇰🇷' },
      { id: 'j-pop', label: 'J-Pop', emoji: '🇯🇵' },
      { id: 'reggae', label: 'Reggae', emoji: '🇯🇲' },
      { id: 'reggaeton', label: 'Reggaeton', emoji: '🔥' },
      { id: 'afrobeats', label: 'Afrobeats', emoji: '🌍' },
      { id: 'latin', label: 'Latin', emoji: '💃' },
      { id: 'gospel', label: 'Gospel', emoji: '🙏' },
      { id: 'classical', label: 'Classical', emoji: '🎻' },
      { id: 'folk', label: 'Folk', emoji: '🪕' },
      { id: 'country', label: 'Country', emoji: '🤠' },
      { id: 'ambient', label: 'Ambient', emoji: '☁️' },
      { id: 'experimental', label: 'Experimental', emoji: '🧪' },
      { id: 'game-music', label: 'Game Music', emoji: '🎮' },
      { id: 'chiptune', label: 'Chiptune', emoji: '👾' },
    ],
  },
  {
    id: 'gaming',
    label: 'Gaming',
    interests: [
      { id: 'gaming', label: 'General Gaming', emoji: '🎮' },
      { id: 'pc-gaming', label: 'PC Gaming', emoji: '🖥️' },
      { id: 'xbox', label: 'Xbox', emoji: '🟩' },
      { id: 'playstation', label: 'PlayStation', emoji: '🟦' },
      { id: 'nintendo-switch', label: 'Nintendo Switch', emoji: '🟥' },
      { id: 'vr-gaming', label: 'VR Gaming', emoji: '🥽' },
      { id: 'mobile-gaming', label: 'Mobile Gaming', emoji: '📱' },
      { id: 'game-dev', label: 'Game Development', emoji: '🛠️' },
      { id: 'retrogaming', label: 'Retro Gaming', emoji: '🕹️' },
      { id: 'tabletop', label: 'Tabletop Games', emoji: '🎲' },
      { id: 'rpgs', label: 'RPGs & D&D', emoji: '⚔️' },
      { id: 'esports', label: 'Esports', emoji: '🏆' },
      { id: 'speedrunning', label: 'Speedrunning', emoji: '⏱️' },
    ],
  },
  {
    id: 'sports',
    label: 'Sports & Fitness',
    interests: [
      { id: 'sports', label: 'General Sports', emoji: '🏅' },
      { id: 'basketball', label: 'Basketball', emoji: '🏀' },
      { id: 'football', label: 'Soccer (Football)', emoji: '⚽' },
      { id: 'american-football', label: 'American Football', emoji: '🏈' },
      { id: 'hockey', label: 'Ice Hockey', emoji: '🏒' },
      { id: 'field-hockey', label: 'Field Hockey', emoji: '🏑' },
      { id: 'baseball', label: 'Baseball', emoji: '⚾' },
      { id: 'cricket', label: 'Cricket', emoji: '🏏' },
      { id: 'rugby', label: 'Rugby', emoji: '🏉' },
      { id: 'lacrosse', label: 'Lacrosse', emoji: '🥍' },
      { id: 'tennis', label: 'Tennis', emoji: '🎾' },
      { id: 'golf', label: 'Golf', emoji: '⛳' },
      { id: 'disc-golf', label: 'Disc Golf', emoji: '🥏' },
      { id: 'ultimate', label: 'Ultimate', emoji: '🥏' },
      { id: 'volleyball', label: 'Volleyball', emoji: '🏐' },
      { id: 'bowling', label: 'Bowling', emoji: '🎳' },
      { id: 'curling', label: 'Curling', emoji: '🥌' },
      { id: 'motorsport', label: 'Motorsport', emoji: '🏁' },
      { id: 'formula-1', label: 'Formula 1', emoji: '🏎️' },
      { id: 'skiing', label: 'Skiing', emoji: '⛷️' },
      { id: 'snowboarding', label: 'Snowboarding', emoji: '🏂' },
      { id: 'skateboarding', label: 'Skateboarding', emoji: '🛹' },
      { id: 'figure-skating', label: 'Figure Skating', emoji: '⛸️' },
      { id: 'surfing', label: 'Surfing', emoji: '🏄' },
      { id: 'swimming', label: 'Swimming', emoji: '🏊' },
      { id: 'cycling', label: 'Cycling', emoji: '🚴' },
      { id: 'bmx', label: 'BMX', emoji: '🚲' },
      { id: 'running', label: 'Running', emoji: '🏃' },
      { id: 'triathlon', label: 'Triathlon', emoji: '🔱' },
      { id: 'climbing', label: 'Climbing', emoji: '🧗' },
      { id: 'martial-arts', label: 'Martial Arts', emoji: '🥋' },
      { id: 'boxing', label: 'Boxing', emoji: '🥊' },
      { id: 'mma', label: 'MMA', emoji: '🥋' },
      { id: 'wrestling', label: 'Wrestling', emoji: '🤼' },
      { id: 'bodybuilding', label: 'Bodybuilding', emoji: '💪' },
      { id: 'crossfit', label: 'CrossFit', emoji: '🏋️' },
      { id: 'weightlifting', label: 'Weightlifting', emoji: '🏋️' },
      { id: 'fitness', label: 'Fitness', emoji: '💪' },
    ],
  },
  {
    id: 'news',
    label: 'News & Politics',
    interests: [
      { id: 'news', label: 'General News', emoji: '📰' },
      { id: 'worldnews', label: 'World News', emoji: '🌍' },
      { id: 'technews', label: 'Tech News', emoji: '💻' },
      { id: 'politics', label: 'Politics', emoji: '🏛️' },
      { id: 'activism', label: 'Activism', emoji: '✊' },
      { id: 'unions', label: 'Labor & Unions', emoji: '👷' },
      { id: 'climate', label: 'Climate & Environment', emoji: '🌱' },
      { id: 'science', label: 'Science', emoji: '🔬' },
      { id: 'space', label: 'Space', emoji: '🚀' },
      { id: 'astronomy', label: 'Astronomy', emoji: '🔭' },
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
      { id: 'robotics', label: 'Robotics', emoji: '🦾' },
      { id: '3d-printing', label: '3D Printing', emoji: '🖨️' },
      { id: 'data-science', label: 'Data Science', emoji: '📊' },
      { id: 'rust', label: 'Rust', emoji: '🦀' },
      { id: 'javascript', label: 'JavaScript & TypeScript', emoji: '🟨' },
      { id: 'python', label: 'Python', emoji: '🐍' },
      { id: 'hardware', label: 'PC Hardware', emoji: '🔧' },
    ],
  },
  {
    id: 'lifestyle',
    label: 'Home & Lifestyle',
    interests: [
      { id: 'homesteading', label: 'Homesteading', emoji: '🏡' },
      { id: 'gardening', label: 'Gardening', emoji: '🌻' },
      { id: 'diy', label: 'DIY & Crafts', emoji: '🔨' },
      { id: 'tiny-houses', label: 'Tiny Houses', emoji: '🏠' },
      { id: 'vanlife', label: 'Van Life', emoji: '🚐' },
      { id: 'minimalism', label: 'Minimalism', emoji: '◻️' },
      { id: 'sustainability', label: 'Sustainability', emoji: '♻️' },
      { id: 'zero-waste', label: 'Zero Waste', emoji: '🗑️' },
      { id: 'thrifting', label: 'Thrifting', emoji: '🛍️' },
      { id: 'woodworking', label: 'Woodworking', emoji: '🪚' },
      { id: 'pottery', label: 'Pottery', emoji: '🏺' },
      { id: 'sewing', label: 'Sewing', emoji: '🧵' },
      { id: 'knitting', label: 'Knitting', emoji: '🧶' },
      { id: 'crochet', label: 'Crochet', emoji: '🪝' },
    ],
  },
  {
    id: 'food',
    label: 'Food & Drink',
    interests: [
      { id: 'food', label: 'Food & Cooking', emoji: '🍳' },
      { id: 'baking', label: 'Baking & Bread', emoji: '🍞' },
      { id: 'vegan', label: 'Vegan', emoji: '🥬' },
      { id: 'vegetarian', label: 'Vegetarian', emoji: '🥗' },
      { id: 'coffee', label: 'Coffee', emoji: '☕' },
      { id: 'tea', label: 'Tea', emoji: '🍵' },
      { id: 'beer', label: 'Beer & Brewing', emoji: '🍺' },
      { id: 'wine', label: 'Wine', emoji: '🍷' },
      { id: 'cocktails', label: 'Cocktails', emoji: '🍸' },
    ],
  },
  {
    id: 'wellness',
    label: 'Wellness & Mind',
    interests: [
      { id: 'mentalhealth', label: 'Mental Health', emoji: '🧠' },
      { id: 'yoga', label: 'Yoga', emoji: '🧘' },
      { id: 'meditation', label: 'Meditation', emoji: '🕯️' },
      { id: 'nutrition', label: 'Nutrition', emoji: '🍎' },
      { id: 'astrology', label: 'Astrology', emoji: '🔮' },
      { id: 'spirituality', label: 'Spirituality', emoji: '🪷' },
    ],
  },
  {
    id: 'hobbies',
    label: 'Hobbies & Collecting',
    interests: [
      { id: 'chess', label: 'Chess', emoji: '♟️' },
      { id: 'poker', label: 'Poker', emoji: '🃏' },
      { id: 'puzzles', label: 'Puzzles', emoji: '🧩' },
      { id: 'vinyl-records', label: 'Vinyl Records', emoji: '💿' },
      { id: 'trading-cards', label: 'Trading Cards', emoji: '🃏' },
      { id: 'model-building', label: 'Model Building', emoji: '🛠️' },
    ],
  },
  {
    id: 'style',
    label: 'Style & Self-Expression',
    interests: [
      { id: 'fashion', label: 'Fashion', emoji: '👗' },
      { id: 'beauty', label: 'Beauty & Makeup', emoji: '💄' },
      { id: 'skincare', label: 'Skincare', emoji: '🧴' },
      { id: 'tattoos', label: 'Tattoos', emoji: '🖋️' },
    ],
  },
  {
    id: 'communities',
    label: 'Communities & Identity',
    interests: [
      { id: 'lgbtq', label: 'LGBTQ+', emoji: '🏳️‍🌈' },
      { id: 'gay', label: 'Gay', emoji: '🏳️‍🌈' },
      { id: 'lesbian', label: 'Lesbian', emoji: '🧡' },
      { id: 'bisexual', label: 'Bisexual', emoji: '🩷' },
      { id: 'transgender', label: 'Transgender', emoji: '🏳️‍⚧️' },
      { id: 'nonbinary', label: 'Non-Binary', emoji: '💛' },
      { id: 'asexual', label: 'Asexual', emoji: '🖤' },
      { id: 'aromantic', label: 'Aromantic', emoji: '💚' },
      { id: 'pansexual', label: 'Pansexual', emoji: '💗' },
      { id: 'polyamory', label: 'Polyamory', emoji: '💞' },
      { id: 'intersex', label: 'Intersex', emoji: '💜' },
      { id: 'disability', label: 'Disability & Accessibility', emoji: '♿' },
      { id: 'neurodiversity', label: 'Neurodiversity', emoji: '🧩' },
    ],
  },
  {
    id: 'faith',
    label: 'Faith & Spirituality',
    interests: [
      { id: 'christianity', label: 'Christianity', emoji: '✝️' },
      { id: 'islam', label: 'Islam', emoji: '☪️' },
      { id: 'judaism', label: 'Judaism', emoji: '✡️' },
      { id: 'hinduism', label: 'Hinduism', emoji: '🕉️' },
      { id: 'buddhism', label: 'Buddhism', emoji: '☸️' },
      { id: 'atheism', label: 'Atheism', emoji: '⚛️' },
      { id: 'paganism', label: 'Paganism', emoji: '🌿' },
    ],
  },
  {
    id: 'travel',
    label: 'Travel & Transport',
    interests: [
      { id: 'travel', label: 'Travel', emoji: '✈️' },
      { id: 'aviation', label: 'Aviation', emoji: '🛫' },
      { id: 'trains', label: 'Trains & Rail', emoji: '🚆' },
      { id: 'cars', label: 'Cars', emoji: '🚗' },
      { id: 'motorcycles', label: 'Motorcycles', emoji: '🏍️' },
      { id: 'camping', label: 'Camping', emoji: '🏕️' },
      { id: 'hiking', label: 'Hiking', emoji: '🥾' },
      { id: 'scuba', label: 'Scuba Diving', emoji: '🤿' },
    ],
  },
  {
    id: 'family',
    label: 'Family & Relationships',
    interests: [
      { id: 'parenting', label: 'Parenting', emoji: '👶' },
      { id: 'pregnancy', label: 'Pregnancy', emoji: '🤰' },
      { id: 'homeschooling', label: 'Homeschooling', emoji: '📖' },
    ],
  },
  {
    id: 'fun',
    label: 'Humor & Pop Culture',
    interests: [
      { id: 'memes', label: 'Memes', emoji: '😂' },
      { id: 'comics', label: 'Comics', emoji: '💬' },
      { id: 'animalsfunny', label: 'Funny Animals', emoji: '🐕' },
      { id: 'pop-culture', label: 'Pop Culture', emoji: '🌟' },
      { id: 'fediverse', label: 'Fediverse', emoji: '🌐' },
    ],
  },
];

export function getTotalInterestCount(): number {
  return INTEREST_CATEGORIES.reduce((sum, cat) => sum + cat.interests.length, 0);
}

// ── Suggestions & custom interests ─────────────────────────────────────────

// "More specific for …" suggestions surfaced when a broad interest in an
// expanded category is selected. Keys are curated picker interest ids (never
// category ids); values are real-world entities — authors, cartoonists/series,
// bands, communities, crafts — beyond the fixed picker vocabulary. A
// suggestion id IS its display text and is stored exactly like a custom
// interest: users.interests is text[], so no schema change is needed.
export const INTEREST_SUGGESTIONS: Record<string, string[]> = {
  books: [
    'Ursula K. Le Guin', 'Octavia E. Butler', 'Terry Pratchett', 'N. K. Jemisin',
    'Frank Herbert', 'The Lord of the Rings', 'Discworld', 'Dune', 'Earthsea',
    'The Left Hand of Darkness',
  ],
  manga: ['Akira', 'Berserk', 'Vagabond', 'Monster', 'Chainsaw Man', 'Nausicaä of the Valley of the Wind'],
  anime: [
    'Neon Genesis Evangelion', 'Cowboy Bebop', 'Spirited Away', 'Princess Mononoke',
    'Attack on Titan', 'Fullmetal Alchemist', 'Studio Ghibli',
  ],
  cartoons: [
    'Bill Watterson', 'Matt Groening', 'Genndy Tartakovsky', 'Pendleton Ward', 'Rebecca Sugar',
    'Calvin and Hobbes', 'Adventure Time', 'SpongeBob SquarePants',
    'Avatar: The Last Airbender', 'Batman: The Animated Series',
  ],
  comics: [
    'Watchmen', 'Sandman', 'Maus', 'Saga', 'X-Men', 'Jack Kirby', 'Frank Miller',
    'Alison Bechdel', 'Marvel Comics', 'DC Comics',
  ],
  movies: ['Akira Kurosawa', 'Hayao Miyazaki', 'Denis Villeneuve', 'Greta Gerwig', 'Spike Lee', 'A24'],
  writing: ['Joan Didion', 'James Baldwin', 'Ocean Vuong', 'Mary Oliver', 'Raymond Carver', 'The Paris Review'],
  photography: ['Fujifilm', 'Leica', 'Darkroom printing', '35mm film', 'Polaroid', 'Lomography', 'Ansel Adams', 'Dorothea Lange'],
  art: ['Frida Kahlo', 'Jean-Michel Basquiat', 'Georgia O’Keeffe', 'Vincent van Gogh', 'Charcoal drawing', 'Urban sketching'],
  history: ['Ancient Rome', 'World War II', 'The Cold War', 'Egyptology', 'Byzantine Empire', 'Historical reenactment'],
  rock: ['Led Zeppelin', 'The Beatles', 'Pink Floyd', 'The Rolling Stones', 'Queen', 'Nirvana', 'Radiohead'],
  metal: ['Black Sabbath', 'Metallica', 'Iron Maiden', 'Slayer', 'Megadeth', 'Opeth', 'Meshuggah', 'Sleep', 'Electric Wizard', 'Bolt Thrower'],
  punk: ['Dead Kennedys', 'Black Flag', 'The Clash', 'Bad Religion', 'Rancid', 'NOFX', 'Misfits', 'Minor Threat', 'Descendents'],
  indie: ['Arcade Fire', 'Neutral Milk Hotel', 'Belle and Sebastian', 'The National', 'Sufjan Stevens', 'Phoebe Bridgers'],
  jazz: ['Miles Davis', 'John Coltrane', 'Bill Evans', 'Thelonious Monk', 'Charles Mingus', 'Alice Coltrane', 'Herbie Hancock'],
  hiphop: ['Kendrick Lamar', 'OutKast', 'A Tribe Called Quest', 'Nas', 'MF DOOM', 'J Dilla', 'Little Simz', 'Tyler, the Creator'],
  'k-pop': ['BTS', 'BLACKPINK', 'SEVENTEEN', 'Stray Kids', 'TWICE', 'NewJeans', 'SHINee', 'Red Velvet'],
  'vinyl-records': ['Blue Note Records', 'Motown', 'Sub Pop', 'Warp Records', 'Numero Group', 'Record Store Day', 'Crate digging'],
  tabletop: [
    'Dungeons & Dragons', 'Pathfinder', 'Call of Cthulhu', 'Warhammer 40,000', 'Gloomhaven',
    'Magic: The Gathering', 'Traveller', 'Shadowrun',
  ],
  retrogaming: ['Super Nintendo', 'Sega Genesis', 'Game Boy', 'Nintendo 64', 'PlayStation 2', 'Dreamcast', 'Arcade cabinets'],
  chess: ['Magnus Carlsen', 'Hikaru Nakamura', 'Bobby Fischer', 'Sicilian Defense', 'Bullet chess', 'Chess960', 'Endgames', 'Fianchetto'],
  woodworking: ['Japanese joinery', 'Hand planes', 'Dovetail joints', 'Paul Sellers', 'Roy Underhill', 'Marquetry'],
  coffee: ['Pour-over', 'Aeropress', 'Single-origin', 'Espresso', 'Cold brew', 'Coffee cupping'],
  gaming: ['Games Done Quick', 'Roguelikes', 'Metroidvanias', 'Game jams', 'Twitch streaming', 'Retro achievements'],
  programming: ['Neovim', 'TypeScript', 'GitHub', 'Open source contribution', 'Vim', 'Self-hosting'],
};

/** Display label for a saved interest id: "emoji Label" when curated, the
 *  raw string otherwise (preserves custom/suggestion capitalization). */
export function getInterestLabel(id: string): string {
  for (const cat of INTEREST_CATEGORIES) {
    const found = cat.interests.find((i) => i.id === id);
    if (found) return `${found.emoji} ${found.label}`;
  }
  return id;
}

/** Trim + collapse whitespace for a typed custom interest; '' when blank. */
export function normalizeCustomInterest(raw: string): string {
  return raw.trim().replace(/\s+/g, ' ');
}

/** Append a typed custom interest. No-op on empty input, a case-insensitive
 *  duplicate, or when the MAX_INTERESTS cap is already reached. */
export function addCustomInterest(list: string[], raw: string): string[] {
  const id = normalizeCustomInterest(raw);
  if (!id || list.length >= MAX_INTERESTS) return list;
  if (list.some((i) => i.toLowerCase() === id.toLowerCase())) return list;
  return [...list, id];
}

/** Toggle an interest id; adds respect the MAX_INTERESTS cap. */
export function toggleInterest(list: string[], id: string, max: number = MAX_INTERESTS): string[] {
  if (list.includes(id)) return list.filter((x) => x !== id);
  if (list.length >= max) return list;
  return [...list, id].slice(0, max);
}
