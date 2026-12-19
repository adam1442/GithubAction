import { defineConfig } from 'vite';
import preact from '@preact/preset-vite';
import { viteSingleFile } from 'vite-plugin-singlefile';

// The web preview is a single self-contained HTML file. The desktop target uses
// normal chunks and never loads the simulated shell.
export default defineConfig(({ mode }) => {
  const desktop = mode === 'tauri';
  const split = desktop || process.env.KEKENIK_SPLIT === '1';
  return {
    base: './',
    plugins: [preact(), ...(split ? [] : [viteSingleFile()])],
    define: { 'import.meta.env.VITE_TARGET': JSON.stringify(desktop ? 'tauri' : 'web') },
    build: {
      sourcemap: false,
      target: 'es2022',
      chunkSizeWarningLimit: 2500,
      rollupOptions: {
        output: split
          ? { manualChunks: (id: string) => (id.includes('node_modules/@xterm') ? 'xterm' : undefined) }
          : {},
      },
    },
  };
});
