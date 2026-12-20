// The title bar's tabs: which ones show and how they look. Library always shows. Phone comes and goes with a
// connected phone unless it is kept. Saved per machine, like the seek bar's look.
export const TAB_STYLES = [
  ['text', 'Text'],
  ['icons', 'Icons'],
  ['both', 'Icons and text'],
  ['compact', 'Icons, open tab named'],
] as const;
export type TabStyle = (typeof TAB_STYLES)[number][0];

/** Every tab that can be hidden, in the order of the title bar. */
export const HIDEABLE_TABS = [
  ['playlists', 'Playlists'],
  ['recent', 'Recent'],
  ['stats', 'Stats'],
  ['discover', 'Discover'],
  ['wishlist', 'Wishlist'],
  ['phone', 'Phone'],
] as const;
export type HideableTab = (typeof HIDEABLE_TABS)[number][0];

const STYLE_KEY = 'selecta.tabStyle';
const HIDDEN_KEY = 'selecta.hiddenTabs';
const PHONE_KEY = 'selecta.keepPhoneTab';

function read(key: string) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function save(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* storage unavailable: the choice lasts for this run */
  }
}
const loadHidden = (): HideableTab[] => {
  const saved = (read(HIDDEN_KEY) ?? '').split(',');
  return HIDEABLE_TABS.map(([tab]) => tab).filter((tab) => saved.includes(tab));
};

export const tabs = $state({
  style: TAB_STYLES.find(([style]) => style === read(STYLE_KEY))?.[0] ?? 'text',
  hidden: loadHidden(),
  /** Whether the Phone tab stays while no phone is connected. */
  keepPhone: read(PHONE_KEY) === 'true',
});

export function setTabStyle(style: TabStyle) {
  tabs.style = style;
  save(STYLE_KEY, style);
}
export function showTab(tab: HideableTab, shown: boolean) {
  tabs.hidden = tabs.hidden.filter((t) => t !== tab);
  if (!shown) tabs.hidden.push(tab);
  save(HIDDEN_KEY, tabs.hidden.join(','));
}
export function setKeepPhone(keep: boolean) {
  tabs.keepPhone = keep;
  save(PHONE_KEY, String(keep));
}
