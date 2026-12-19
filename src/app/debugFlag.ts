/** Debug tooling (`window.__kekenikDebug`, the `?debug=1` HUD) exists only in dev builds or when the URL carries `debug=1`; never in the desktop release build. */
export const DEBUG: boolean =
  import.meta.env.DEV || (import.meta.env.VITE_TARGET !== 'tauri' && /[?&]debug=1(?:&|$)/.test(window.location.search));
