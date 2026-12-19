import { defineConfig } from 'vite';
import preact from '@preact/preset-vite';
import { viteSingleFile } from 'vite-plugin-singlefile';

// Default build (`npm run build` / `build:web`) = one self-contained dist/index.html (web preview, Mock backend).
// `--mode desktop` (`build:desktop`, used by Tauri) or KEKENIK_SPLIT=1 builds a normal multi-chunk bundle with a dedicated xterm vendor chunk.
// `.env.desktop` sets VITE_TARGET=tauri, which removes the Mock backend from the bundle.
export default defineConfig(({ mode }) => {
  const split = mode === 'desktop' || process.env.KEKENIK_SPLIT === '1';
  return {
    base: './',
    plugins: [preact(), ...(split ? [] : [viteSingleFile()])],
    build: {
      sourcemap: false,
      target: 'es2022',
      chunkSizeWarningLimit: 2500,
      rollupOptions: {
        output: split ? { manualChunks: (id: string) => (id.includes('node_modules/@xterm') ? 'xterm' : undefined) } : {},
      },
    },
  };
});
