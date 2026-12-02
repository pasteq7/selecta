// Customizable player bar layout, shared by the player bar (which edits it) and Theater (which follows it).
export type Part =
  | 'art'
  | 'format'
  | 'like'
  | 'shuffle'
  | 'likedOnly'
  | 'previous'
  | 'next'
  | 'eq'
  | 'repeat'
  | 'timeline'
  | 'volume'
  | 'theater'
  | 'queue';
export type Zone = 'start' | 'end' | 'output';
// `more`: the Queue slot becomes a "More" (⋯) button whose menu holds Queue and every hidden control.
export type Layout = { hidden: Part[]; zones: Record<Zone, Part[]>; more?: boolean };
