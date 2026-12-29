import { useQuery } from '@connectrpc/connect-query';
import { del, get, set } from 'idb-keyval';
import { create } from 'zustand';
import { createJSONStorage, persist } from 'zustand/middleware';
import { api, explain, forget, isRefusal, isSignedOut, me, methods, refreshLinks, useAction } from './api';
import { newId } from './lib/browser';
import { plural } from './lib/format';
import { tell } from './ui/tell';

/** A link made without a connection. */
export interface Waiting {
  /** Sent along, so that sending it twice makes one link. */
  id: string;
  /** The account that added it. */
  owner: string;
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

const SAVED = 'short.queue';

/** Links to create when there is a connection, kept on this device. */
const useQueue = create<{ links: Waiting[] }>()(
  persist(() => ({ links: [] as Waiting[] }), {
    name: SAVED,
    storage: createJSONStorage(() => ({
      getItem: async (k) => (await get<string>(k)) ?? null,
      setItem: (k, v) => set(k, v),
      removeItem: (k) => del(k),
    })),
  }),
);

/** Do something in one tab at a time. */
// Locks exist only over HTTPS, as does working offline.
const alone = <T>(name: string, run: () => Promise<T>): Promise<T> =>
  navigator.locks ? (navigator.locks.request(name, run) as Promise<T>) : run();

/** Change the list as it is now, another tab's changes included. */
const change = (to: (links: Waiting[]) => Waiting[]) =>
  alone(`${SAVED}.save`, async () => {
    await useQueue.persist.rehydrate();
    useQueue.setState((s) => ({ links: to(s.links) }));
    // Returns once the change is stored.
    await get(SAVED).catch(console.warn);
  });

export const add = (link: Omit<Waiting, 'id' | 'owner' | 'createdAt'>) => {
  const waiting = { ...link, id: newId(), owner: me() ?? '', createdAt: Date.now() / 1000 };
  return change((all) => [waiting, ...all]);
};
export const drop = (id: string) => change((all) => all.filter((l) => l.id !== id));
const dropMine = () => {
  const owner = me();
  return change((all) => all.filter((l) => l.owner !== owner));
};

/** Sign out, and leave nothing of the account on this device. */
export const useLeave = () =>
  useAction(async () => {
    await api.signOut({});
    await dropMine();
    await forget();
    // A full load, so nothing of this account stays in memory.
    location.assign('/');
  });

/** The waiting links of the signed-in account. */
export function useWaiting(): Waiting[] {
  const links = useQueue((s) => s.links);
  const { data } = useQuery(methods.getAccount);
  return links.filter((l) => l.owner === data?.email);
}

/** Returns whether to try again later. */
async function sendAll(): Promise<boolean> {
  await useQueue.persist.rehydrate();
  const ready = () => useQueue.getState().links.filter((l) => !l.problem);
  if (!ready().length) return false;
  let made = 0;
  let refused = 0;
  let left = false;
  try {
    // Asked, not remembered: another tab may have changed who it is.
    const { email } = await api.getAccount({});
    for (const link of ready().filter((l) => l.owner === email).reverse()) {
      try {
        await api.shortenLink({
          url: link.url,
          alias: link.alias || undefined,
          host: link.host || undefined,
          expiresAt: link.expiresAt ? BigInt(link.expiresAt) : undefined,
          password: link.password || undefined,
          requestId: link.id,
        });
        await drop(link.id);
        made++;
      } catch (e) {
        if (!isRefusal(e)) throw e;
        refused++;
        const problem = explain(e).message;
        await change((all) => all.map((l) => (l.id === link.id ? { ...l, problem } : l)));
      }
    }
  } catch (e) {
    // Signing in sends them.
    left = !isSignedOut(e);
  }
  if (made) await refreshLinks();
  if (refused) tell(`${plural(refused, 'link')} couldn’t be created. The list says why.`);
  else if (made) tell(`Created ${plural(made, 'link')} you added offline`);
  return left;
}

const FIRST_PAUSE = 2000;
const LAST_PAUSE = 5 * 60_000;
let timer: ReturnType<typeof setTimeout> | undefined;

/** Create the waiting links, trying again until there is an answer. */
export async function flush(pause = FIRST_PAUSE) {
  clearTimeout(timer);
  // Being back online calls this again.
  if (!navigator.onLine) return;
  const left = await alone(SAVED, sendAll);
  clearTimeout(timer);
  if (left) timer = setTimeout(() => void flush(Math.min(pause * 2, LAST_PAUSE)).catch(console.warn), pause);
}
