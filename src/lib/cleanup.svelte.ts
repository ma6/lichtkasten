// "Tidy Up" (#42, #43) asked for from the folder tree: the page opens the
// folder and then the view (+page.svelte watches this).

export const cleanupRequest = $state<{ path: string | null }>({ path: null });
