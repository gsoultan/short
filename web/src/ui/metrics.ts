import { useQuery } from '@tanstack/react-query';
import { api, live } from '../api';
import type { Metrics } from '../gen/short_pb';

const KEY = ['metrics'];
export const MINUTES = 5;

/** One sample. What the server's system does not tell is missing. */
export interface Point {
  at: number;
  visits: number;
  cpu?: number;
  machineCpu?: number;
  memory?: number;
  machineMemory?: number;
}

export interface Seen {
  now: Metrics;
  points: Point[];
}

export const number = (n?: bigint) => (n === undefined ? undefined : Number(n));

/** Ask only for what is new, and forget what is too old to show. */
async function read({ signal }: { signal: AbortSignal }): Promise<Seen> {
  const seen = live.getQueryData<Seen>(KEY)?.points ?? [];
  const now = await api.getMetrics({ after: BigInt(seen.at(-1)?.at ?? 0) }, { signal });
  const points = [
    ...seen,
    ...now.samples.map((s) => ({
      at: Number(s.at),
      visits: s.visits,
      cpu: s.cpu,
      machineCpu: s.machineCpu,
      memory: number(s.memory),
      machineMemory: number(s.machineMemory),
    })),
  ];
  const oldest = (points.at(-1)?.at ?? 0) - MINUTES * 60_000;
  return { now, points: points.filter((p) => p.at >= oldest) };
}

/**
 * What the server uses of its machine, asked again every `seconds`. It
 * stops by itself while the page is hidden. Only administrators may ask.
 */
export const useMetrics = (seconds: number) =>
  useQuery({ queryKey: KEY, queryFn: read, refetchInterval: seconds * 1000, structuralSharing: false }, live);
