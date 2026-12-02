// Lets the player bar's Next/Previous step through Discovery's playable previews while a preview clip plays.
// Discovery registers the handler; the player bar only calls it.
export const previewNav = $state<{ step: ((delta: 1 | -1) => Promise<void>) | null }>({ step: null });
