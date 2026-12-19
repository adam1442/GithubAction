/** Debug tooling (`window.__kekenikDebug`, the `?debug=1` HUD) exists only in dev builds or when the URL carries `debug=1`. */
export const DEBUG: boolean = import.meta.env.DEV || /[?&]debug=1(?:&|$)/.test(window.location.search);
