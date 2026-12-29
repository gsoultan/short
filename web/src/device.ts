import { useMediaQuery } from '@mantine/hooks';
import { create } from 'zustand';
import { persist } from 'zustand/middleware';

export type Look = 'light' | 'dark';

/** The browser's offer to install the app. */
interface InstallPrompt extends Event {
  prompt(): Promise<{ outcome: 'accepted' | 'dismissed' }>;
}

interface Device {
  /** Chosen by hand; otherwise the system's look is used. */
  look?: Look;
  /** Whether links are kept on this device. */
  offline: boolean;
  /** Whether the menu at the side shows only its icons. */
  narrow: boolean;
  installer?: InstallPrompt;
  set(change: Partial<Device>): void;
}

/** Choices that belong to this device, not the account. */
export const useDevice = create<Device>()(
  persist((set) => ({ offline: true, narrow: false, set }), {
    // look.js reads this too.
    name: 'short.device',
    partialize: ({ look, offline, narrow }) => ({ look, offline, narrow }),
  }),
);

export function useLook(): [Look, () => void] {
  const { look, set } = useDevice();
  const dark = useMediaQuery('(prefers-color-scheme: dark)', undefined, { getInitialValueInEffect: false });
  const now = look ?? (dark ? 'dark' : 'light');
  return [now, () => set({ look: now === 'dark' ? 'light' : 'dark' })];
}

window.addEventListener('beforeinstallprompt', (e) => {
  e.preventDefault();
  useDevice.setState({ installer: e as InstallPrompt });
});
window.addEventListener('appinstalled', () => useDevice.setState({ installer: undefined }));
