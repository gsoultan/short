import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';
import { VitePWA } from 'vite-plugin-pwa';

const server = 'http://localhost:8080';

export default defineConfig({
  plugins: [
    react(),
    tailwindcss(),
    VitePWA({
      registerType: 'prompt',
      injectRegister: false,
      includeAssets: ['look.js', 'icon.svg', 'icon-180.png'],
      manifest: {
        id: '/app',
        name: 'short',
        short_name: 'short',
        description: 'Short links you can share, change and count.',
        start_url: '/app',
        scope: '/',
        display: 'standalone',
        background_color: '#FAFAF9',
        theme_color: '#FAFAF9',
        icons: [
          { src: '/icon-192.png', sizes: '192x192', type: 'image/png' },
          { src: '/icon-512.png', sizes: '512x512', type: 'image/png' },
          { src: '/icon-maskable-512.png', sizes: '512x512', type: 'image/png', purpose: 'maskable' },
        ],
      },
      workbox: {
        globPatterns: ['**/*.{js,css,html,woff2}'],
        // Every other address on this host is a short link, which only the
        // server can answer.
        navigateFallback: '/index.html',
        // Matched against the path with its query.
        navigateFallbackAllowlist: [/^\/(\?|$)/, /^\/app([/?]|$)/],
        cleanupOutdatedCaches: true,
      },
    }),
  ],
  build: { target: 'es2024', assetsInlineLimit: 0 },
  worker: { format: 'es' },
  server: { proxy: { '/short.ShortService': server, '/api': server } },
});
