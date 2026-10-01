// A small, bundled emoji set for page icons: enough choice without a large
// dataset, and it works offline. Each entry is [emoji, search words].

export const EMOJI_GROUPS: { name: string; emoji: [string, string][] }[] = [
  {
    name: 'Objects',
    emoji: [
      ['📄', 'page document paper'],
      ['📝', 'memo note write'],
      ['📓', 'notebook journal'],
      ['📚', 'books library reading'],
      ['📖', 'book open read'],
      ['🗂️', 'folders index dividers'],
      ['📁', 'folder files'],
      ['📌', 'pin pushpin'],
      ['📎', 'paperclip attach'],
      ['🔖', 'bookmark'],
      ['🏷️', 'label tag'],
      ['🗓️', 'calendar plan week'],
      ['📅', 'date calendar'],
      ['⏰', 'alarm clock time'],
      ['✏️', 'pencil edit draft'],
      ['🖊️', 'pen write'],
      ['🧾', 'receipt bill'],
      ['💼', 'briefcase work job'],
      ['💡', 'idea bulb light'],
      ['🔑', 'key password'],
      ['🔒', 'lock private secure'],
      ['🧰', 'toolbox tools'],
      ['🔧', 'wrench fix tool'],
      ['⚙️', 'gear settings config'],
      ['🖥️', 'desktop computer server'],
      ['💻', 'laptop computer code'],
      ['📱', 'phone mobile'],
      ['💾', 'disk save backup'],
      ['📦', 'package box shipping'],
      ['🎁', 'gift present'],
      ['💰', 'money bag budget'],
      ['💳', 'card credit payment'],
      ['🧪', 'test experiment lab'],
      ['🔬', 'microscope science research'],
      ['🧭', 'compass direction'],
      ['🗺️', 'map travel'],
    ],
  },
  {
    name: 'Symbols',
    emoji: [
      ['✅', 'check done task'],
      ['☑️', 'checkbox todo'],
      ['❗', 'important exclamation'],
      ['❓', 'question'],
      ['⚠️', 'warning caution'],
      ['⭐', 'star favorite'],
      ['✨', 'sparkles new magic'],
      ['🔥', 'fire hot urgent'],
      ['❤️', 'heart love'],
      ['💬', 'chat speech comment'],
      ['🎯', 'target goal'],
      ['🚀', 'rocket launch project'],
      ['🏁', 'finish flag'],
      ['🔔', 'bell reminder notification'],
      ['♻️', 'recycle repeat'],
      ['🧠', 'brain think knowledge'],
      ['👀', 'eyes look review'],
      ['👋', 'wave hello welcome'],
      ['👍', 'thumbs up ok'],
      ['🙌', 'celebrate hands'],
      ['🎉', 'party celebrate tada'],
      ['🏆', 'trophy win award'],
      ['📈', 'chart up growth stats'],
      ['📊', 'bar chart stats data'],
    ],
  },
  {
    name: 'Life',
    emoji: [
      ['🏠', 'home house'],
      ['🏡', 'garden house home'],
      ['🍲', 'food recipe stew cooking'],
      ['🍳', 'cooking breakfast egg'],
      ['☕', 'coffee break'],
      ['🛒', 'shopping cart groceries'],
      ['🧺', 'laundry basket chores'],
      ['🧹', 'broom cleaning chores'],
      ['🏃', 'running exercise sport'],
      ['🏋️', 'gym workout weights'],
      ['🧘', 'yoga meditate calm'],
      ['🩺', 'health doctor medical'],
      ['💊', 'pill medicine'],
      ['🎵', 'music note song'],
      ['🎮', 'game video gaming'],
      ['🎬', 'movie film'],
      ['📷', 'camera photo'],
      ['🎨', 'art palette paint design'],
      ['✈️', 'plane travel trip flight'],
      ['⛺', 'tent camping trip'],
      ['🏖️', 'beach vacation holiday'],
      ['🚗', 'car drive'],
      ['🎓', 'graduation school study'],
      ['👶', 'baby kid'],
      ['🐶', 'dog pet'],
      ['🐱', 'cat pet'],
    ],
  },
  {
    name: 'Nature',
    emoji: [
      ['🌱', 'seedling plant grow start'],
      ['🌿', 'herb leaf plant'],
      ['🌳', 'tree'],
      ['🌸', 'blossom flower spring'],
      ['🌻', 'sunflower summer'],
      ['🍂', 'autumn fall leaves'],
      ['❄️', 'snow winter cold'],
      ['☀️', 'sun weather'],
      ['🌙', 'moon night'],
      ['🌈', 'rainbow'],
      ['🌊', 'wave ocean sea water'],
      ['⛰️', 'mountain hike'],
      ['🌍', 'globe world earth'],
      ['🍎', 'apple fruit'],
      ['🍋', 'lemon fruit'],
      ['🍕', 'pizza food'],
    ],
  },
];

/** Every emoji whose search words start with (or contain) the query. */
export function searchEmoji(query: string): string[] {
  const q = query.trim().toLowerCase();
  const all = EMOJI_GROUPS.flatMap((g) => g.emoji);
  if (!q) return all.map(([e]) => e);
  const prefix = all.filter(([, words]) => words.split(' ').some((w) => w.startsWith(q)));
  const rest = all.filter(([, words]) => !prefix.some(([, w]) => w === words) && words.includes(q));
  return [...prefix, ...rest].map(([e]) => e);
}

export function randomEmoji(): string {
  const all = EMOJI_GROUPS.flatMap((g) => g.emoji);
  return all[Math.floor(Math.random() * all.length)][0];
}
