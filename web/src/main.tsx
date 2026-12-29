import '@fontsource/inter/latin-400.css';
import '@fontsource/inter/latin-500.css';
import '@fontsource/inter/latin-600.css';
import '@fontsource/inter/latin-700.css';
import '@fontsource/jetbrains-mono/latin-500.css';
import '@fontsource/space-grotesk/latin-600.css';
import '@fontsource/space-grotesk/latin-700.css';
import './app.css';
import { TransportProvider } from '@connectrpc/connect-query';
import { MantineProvider } from '@mantine/core';
import { Notifications } from '@mantine/notifications';
import { QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import { StrictMode, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { registerSW } from 'virtual:pwa-register';
import { keepOffline, queries, transport } from './api';
import { useDevice, useLook } from './device';
import { flush } from './queue';
import { router } from './router';
import { theme, variables } from './theme';
import { tell } from './ui/tell';

function App() {
  const [look] = useLook();
  useEffect(() => {
    document.querySelector('meta[name=theme-color]')?.setAttribute('content', look === 'dark' ? '#1C1C20' : '#FFFFFF');
  }, [look]);
  return (
    <MantineProvider theme={theme} forceColorScheme={look} cssVariablesResolver={variables}>
      <Notifications position="bottom-center" limit={2} containerWidth={460} />
      <RouterProvider router={router} />
    </MantineProvider>
  );
}

async function start() {
  // Storage can be full or turned off; the app works without it.
  if (useDevice.getState().offline) await keepOffline(true).catch(console.warn);
  createRoot(document.getElementById('root') as HTMLElement).render(
    <StrictMode>
      <TransportProvider transport={transport}>
        <QueryClientProvider client={queries}>
          <App />
        </QueryClientProvider>
      </TransportProvider>
    </StrictMode>,
  );
  const send = () => void flush().catch(console.warn);
  window.addEventListener('online', send);
  document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && send());
  send();
}

const update = registerSW({
  onNeedRefresh: () => tell('A new version is ready.', () => void update(true), 'Reload'),
});

void start();
