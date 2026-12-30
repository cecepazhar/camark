// Satu dialog dukungan untuk seluruh aplikasi; dipasang sekali di +layout.svelte.
export const support = $state<{ open: boolean }>({ open: false });
