// Date headings for newest-first lists: Today, Yesterday, This week, This month, then month names.
export function dateBucket(at: number | null | undefined, now: Date): string {
  if (!at) return 'Earlier';
  const date = new Date(at * 1000),
    today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const days = Math.floor((today - new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()) / 86400000);
  if (days <= 0) return 'Today';
  if (days === 1) return 'Yesterday';
  if (days < 7) return 'This week';
  if (days < 31) return 'This month';
  return date.toLocaleDateString(
    undefined,
    date.getFullYear() === now.getFullYear() ? { month: 'long' } : { month: 'long', year: 'numeric' }
  );
}
