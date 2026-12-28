import { del, get, set } from 'idb-keyval';
import { create } from 'zustand';
import { createJSONStorage, persist } from 'zustand/middleware';
import { api, explain, isRefusal, isSignedOut, refreshLinks } from './api';
import { plural } from './lib/format';
import { tell } from './ui/tell';

/** A link made without a connection. */
export interface Waiting {
  id: string;
  url: string;
  alias: string;
  host: string;
  /** Seconds; 0 for never. */
  expiresAt: number;
  password: string;
  createdAt: number;
  /** Why the server refused it. */
  problem?: string;
}

interface Queue {
  links: Waiting[];
  add(link: Omit<Waiting, 'id' | 'createdAt'>): void;
  drop(id: string): void;
}

/** Links to create when there is a connection, kept on this device. */
export const useQueue = create<Queue>()(
  persist(
    (change) => ({
      links: [],
      add: (link) =>
        change((s) => ({
          links: [{ ...link, id: crypto.randomUUID?.() ?? String(Math.random()), createdAt: Date.now() / 1000 }, ...s.links],
        })),
      drop: (id) => change((s) => ({ links: s.links.filter((l) => l.id !== id) })),
    }),
    {
      name: 'short.queue',
      storage: createJSONStorage(() => ({
        getItem: async (k) => (await get<string>(k)) ?? null,
        setItem: (k, v) => set(k, v),
        removeItem: (k) => del(k),
      })),
      partialize: ({ links }) => ({ links }),
    },
  ),
);

async function sendAll() {
  // Another tab may have sent some of them.
  await useQueue.persist.rehydrate();
  let made = 0;
  let refused = 0;
  for (const link of useQueue.getState().links.filter((l) => !l.problem).reverse()) {
    try {
      await api.shortenLink({
        url: link.url,
        alias: link.alias || undefined,
        host: link.host || undefined,
        expiresAt: link.expiresAt ? BigInt(link.expiresAt) : undefined,
        password: link.password || undefined,
      });
      useQueue.getState().drop(link.id);
      made++;
    } catch (e) {
      if (isSignedOut(e) || !isRefusal(e)) break;
      refused++;
      const problem = explain(e).message;
      useQueue.setState((s) => ({ links: s.links.map((l) => (l.id === link.id ? { ...l, problem } : l)) }));
    }
  }
  if (made) await refreshLinks();
  if (refused) tell(`${plural(refused, 'link')} couldn’t be created. The list says why.`);
  else if (made) tell(`Created ${plural(made, 'link')} you added offline`);
}

/** Create the waiting links, in one tab at a time. */
export async function flush() {
  if (!navigator.onLine) return;
  // Locks exist only over HTTPS, as does working offline.
  if (navigator.locks) await navigator.locks.request('short.queue', sendAll);
  else await sendAll();
}
