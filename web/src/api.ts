import { Code, ConnectError, createClient } from '@connectrpc/connect';
import { addStaticKeyToTransport, createConnectQueryKey } from '@connectrpc/connect-query';
import { createConnectTransport } from '@connectrpc/connect-web';
import type { DescMethodUnary } from '@bufbuild/protobuf';
import { QueryCache, QueryClient, useMutation } from '@tanstack/react-query';
import { type PersistedClient, persistQueryClientRestore, persistQueryClientSubscribe } from '@tanstack/react-query-persist-client';
import { del, get, set } from 'idb-keyval';
import { ErrorInfoSchema } from './gen/errors_pb';
import { type Account, ShortService } from './gen/short_pb';
import { useDevice } from './device';
import { tell } from './ui/tell';

// The key is part of every saved query, so it must not change between
// visits.
export const transport = addStaticKeyToTransport(
  createConnectTransport({ baseUrl: location.origin, defaultTimeoutMs: 30_000 }),
  'short',
);
export const api = createClient(ShortService, transport);
export const methods = ShortService.method;

const WEEK = 7 * 24 * 60 * 60 * 1000;

export const isOutage = (e: unknown) =>
  !(e instanceof ConnectError) || [Code.Unavailable, Code.Unknown, Code.DeadlineExceeded].includes(e.code);
export const isSignedOut = (e: unknown) => e instanceof ConnectError && e.code === Code.Unauthenticated;

/** A failure the same request would meet again, such as a taken name. */
export const isRefusal = (e: unknown) =>
  e instanceof ConnectError &&
  [Code.InvalidArgument, Code.AlreadyExists, Code.NotFound, Code.FailedPrecondition, Code.PermissionDenied].includes(e.code);

/** Read every second while it is shown, so it is never kept on the device. */
export const live = new QueryClient({
  queryCache: new QueryCache({ onError: (e) => isSignedOut(e) && whenSignedOut() }),
  defaultOptions: { queries: { gcTime: 0, retry: false } },
});

let whenSignedOut = () => {};
export const onSignedOut = (f: () => void) => {
  whenSignedOut = f;
};

export const queries = new QueryClient({
  queryCache: new QueryCache({ onError: (e) => isSignedOut(e) && whenSignedOut() }),
  defaultOptions: {
    queries: { staleTime: 10_000, gcTime: WEEK, retry: (n, e) => n < 2 && isOutage(e) },
    // Off, a request fails at once instead of waiting for a connection.
    mutations: { networkMode: 'always' },
  },
});

export const accountKey = createConnectQueryKey({ schema: ShortService.method.getAccount, transport, input: {}, cardinality: 'finite' });

/** The email of the signed-in account. */
export const me = () => queries.getQueryData<Account>(accountKey)?.email;

/** Read these again wherever they are shown. */
export const refresh = (...list: DescMethodUnary[]) =>
  Promise.all(
    list.map((schema) =>
      queries.invalidateQueries({ queryKey: createConnectQueryKey({ schema, transport, cardinality: undefined }) }),
    ),
  );

export const refreshLinks = () => refresh(methods.listLinks, methods.getOverview, methods.getLink, methods.listDomains);

// What was read last is kept on the device, to be shown without a
// connection. IndexedDB takes it as it is, 64-bit numbers included.
const SAVED = 'short.queries';
const persister = {
  persistClient: (c: PersistedClient) => set(SAVED, c),
  restoreClient: () => get<PersistedClient>(SAVED),
  removeClient: () => del(SAVED),
};

let stopSaving: (() => void) | undefined;

/** Start or stop keeping what is read on this device. */
export async function keepOffline(on: boolean) {
  stopSaving?.();
  stopSaving = undefined;
  if (!on) return persister.removeClient();
  await persistQueryClientRestore({ queryClient: queries, persister, maxAge: WEEK });
  // Shown at once, and read again as soon as there is a connection.
  void queries.invalidateQueries({ refetchType: 'none' });
  stopSaving = persistQueryClientSubscribe({
    queryClient: queries,
    persister,
    dehydrateOptions: { shouldDehydrateQuery: (q) => q.state.status === 'success' && !q.meta?.passing },
  });
}

/** Forget everything about the account that was signed in. */
export async function forget() {
  stopSaving?.();
  stopSaving = undefined;
  queries.clear();
  live.clear();
  await persister.removeClient();
  if (useDevice.getState().offline) await keepOffline(true);
}

export interface Problem {
  message: string;
  /** What is wrong with each field, by the server's name for it. */
  fields: Record<string, string>;
}

/** What to tell a person about a failed call. */
export function explain(e: unknown): Problem {
  if (!navigator.onLine) return { message: 'You’re offline. Try again when you’re connected.', fields: {} };
  if (!(e instanceof ConnectError) || isOutage(e) || e.code === Code.Internal) {
    return { message: 'Something went wrong. Try again in a moment.', fields: {} };
  }
  return { message: e.rawMessage, fields: e.findDetails(ErrorInfoSchema)[0]?.metadata ?? {} };
}

/** Something a button does. Says why when it fails. */
export function useAction<T = void>(run: (input: T) => Promise<unknown>) {
  return useMutation({ mutationFn: run, onError: (e) => tell(explain(e).message) });
}
