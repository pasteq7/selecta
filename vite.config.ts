import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  optimizeDeps: { entries: ['index.html', 'mini.html'] },
  // The main window and the mini player window (see src-tauri/src/tray.rs).
  build: { rollupOptions: { input: { main: 'index.html', mini: 'mini.html' } } },
  server: {
    host: '127.0.0.1', port: 1420, strictPort: true,
    watch: {
      followSymlinks: false,
      // Tauri watches Rust; runtime profiles contain deliberate junction-loop fixtures.
      ignored: [/(^|[/\\])(?:\.local|\.cache|src-tauri|third-party|dist)(?:[/\\]|$)/],
    },
    fs: {
      deny: ['.env', '.env.*', '*.{crt,pem,key,p12,pfx,cer,der}', '.npmrc', '.yarnrc.yml', '**/.git/**', '**/.local/**', '**/.cache/**'],
    },
  },
});
