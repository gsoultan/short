import { Card } from '@mantine/core';
import { useQuery } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { api, live } from '../api';
import type { Metrics as Answer } from '../gen/short_pb';
import { clock, count, fine, relative, size } from '../lib/format';
import { LiveChart, type Series } from '../ui/LiveChart';
import { Await, Bar, Figure, Heading, Page } from '../ui/parts';

const KEY = ['metrics'];
const SECOND = 1000;
const MINUTES = 5;

/** One sample. What the server's system does not tell is missing. */
interface Point {
  at: number;
  visits: number;
  cpu?: number;
  machineCpu?: number;
  memory?: number;
  machineMemory?: number;
}

interface Seen {
  now: Answer;
  points: Point[];
}

const number = (n?: bigint) => (n === undefined ? undefined : Number(n));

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
  const oldest = (points.at(-1)?.at ?? 0) - MINUTES * 60 * SECOND;
  return { now, points: points.filter((p) => p.at >= oldest) };
}

/** What only the server's admin sees: what it uses of its machine, live. */
export function Metrics() {
  // Stops by itself while the page is hidden.
  const metrics = useQuery({ queryKey: KEY, queryFn: read, refetchInterval: SECOND, structuralSharing: false }, live);
  return (
    <Page>
      <Heading title="Metrics">What this server uses of its machine, every second for the last five minutes.</Heading>
      <Await query={metrics}>
        {({ now, points }) => (
          <>
            {metrics.isError && (
              <p role="status" className="font-semibold text-bad">
                The server doesn’t answer. These numbers are from {clock(points.at(-1)?.at ?? metrics.dataUpdatedAt)}.
              </p>
            )}
            <Numbers now={now} points={points} />
          </>
        )}
      </Await>
    </Page>
  );
}

function Numbers({ now, points }: Seen) {
  const last = points.at(-1);
  const show = (n: number | undefined, as: (n: number) => string) => (n === undefined ? 'Not known' : as(n));
  const used = now.diskTotal !== undefined && now.diskFree !== undefined ? Number(now.diskTotal - now.diskFree) : undefined;
  return (
    <>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(130px,1fr))] gap-3">
        <Figure label="Processor">{show(last?.cpu, fine)}</Figure>
        <Figure label="Memory">{show(last?.memory, size)}</Figure>
        <Figure label="Visits a second">{show(last?.visits, rate)}</Figure>
      </div>
      <Chart
        title="Processor"
        about={`Share of ${now.cores === 1 ? 'the one core' : `all ${count(now.cores)} cores`}.`}
        points={points}
        series={[
          { name: 'cpu', label: 'short', color: 'var(--bar)' },
          { name: 'machineCpu', label: 'Whole machine', color: 'var(--mut)' },
        ]}
        format={fine}
      />
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(400px,100%),1fr))] gap-4">
        <Chart title="Memory" points={points} series={[{ name: 'memory', label: 'short', color: 'var(--bar)' }]} format={size} />
        <Chart title="Visits a second" points={points} series={[{ name: 'visits', label: 'Visits a second', color: 'var(--bar)' }]} format={rate} />
        <Card component="section" pb={8}>
          <h2 className="font-head text-lg font-bold">Machine</h2>
          <ul className="divide-y divide-line">
            <Use name="Memory in use" used={last?.machineMemory} total={number(now.memoryTotal)} />
            <Use name="Disk in use" used={used} total={number(now.diskTotal)} />
          </ul>
        </Card>
        <Card component="section" pb={8}>
          <h2 className="font-head text-lg font-bold">Data</h2>
          <ul className="divide-y divide-line">
            <Line name="Links and accounts">{size(now.databaseBytes)}</Line>
            <Line name="Click history">{size(now.historyBytes)}</Line>
            <Line name="Clicks lost to a slow disk">{count(now.clicksDropped)}</Line>
            <Line name="Server started">{relative(now.startedAt)}</Line>
          </ul>
        </Card>
      </div>
    </>
  );
}

const rate = (n: number) => n.toLocaleString('en-US', { maximumFractionDigits: n < 10 ? 1 : 0 });

const Line = ({ name, children }: { name: string; children: ReactNode }) => (
  <li className="flex justify-between gap-3 py-3">
    <span>{name}</span>
    <strong className="text-right tabular-nums">{children}</strong>
  </li>
);

const Use = ({ name, used, total }: { name: string; used?: number; total?: number }) => (
  <li className="py-3">
    <div className="mb-2 flex flex-wrap justify-between gap-x-3">
      <span>{name}</span>
      <strong className="tabular-nums">{used === undefined || !total ? 'Not known' : `${size(used)} of ${size(total)}`}</strong>
    </div>
    {used !== undefined && !!total && <Bar part={used / total} />}
  </li>
);

type Measure = Exclude<keyof Point, 'at'>;

function Chart({ title, about, points, series, format }: {
  title: string;
  about?: string;
  points: Point[];
  series: [Series<Measure>, ...Series<Measure>[]];
  format: (n: number) => string;
}) {
  const main = series[0].name;
  const top = points.reduce<Point | undefined>((a, p) => ((p[main] ?? -1) > (a?.[main] ?? -1) ? p : a), undefined);
  const highest = top ? `Highest: ${format(top[main] ?? 0)} at ${clock(top.at)}` : 'Nothing measured yet';
  return (
    <Card component="section" aria-label={title}>
      <h2 className="font-head text-lg font-bold">{title}</h2>
      <p className="mb-4 text-[15px] text-mut">
        {highest}. {about}
      </p>
      <LiveChart
        points={points}
        series={series}
        minutes={MINUTES}
        format={format}
        label={`Line chart of the last ${MINUTES} minutes. ${highest}.`}
      />
    </Card>
  );
}
