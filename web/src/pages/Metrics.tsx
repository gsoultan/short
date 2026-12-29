import { Card } from '@mantine/core';
import type { ReactNode } from 'react';
import { clock, count, fine, relative, size } from '../lib/format';
import { LiveChart, type Series } from '../ui/LiveChart';
import { MINUTES, type Point, type Seen, useMetrics } from '../ui/metrics';
import { Await, Figure, Figures, Heading, Page } from '../ui/parts';
import { For } from '../ui/role';
import { Meters } from '../ui/ServerUse';

/** What the server uses of its machine, live. */
export const Metrics = () => (
  <For may="administer">
    <Live />
  </For>
);

function Live() {
  const metrics = useMetrics(1);
  return (
    <Page>
      <Heading title="Metrics">What this server uses of its machine, every second for the last five minutes.</Heading>
      <Await query={metrics}>
        {(seen) => (
          <>
            {metrics.isError && (
              <p role="status" className="font-semibold text-bad">
                The server doesn’t answer. These numbers are from {clock(seen.points.at(-1)?.at ?? metrics.dataUpdatedAt)}.
              </p>
            )}
            <Numbers {...seen} />
          </>
        )}
      </Await>
    </Page>
  );
}

function Numbers({ now, points }: Seen) {
  const last = points.at(-1);
  const show = (n: number | undefined, as: (n: number) => string) => (n === undefined ? 'Not known' : as(n));
  return (
    <>
      <Card component="section" aria-label="Whole machine">
        <h2 className="mb-3 text-base font-semibold">Whole machine</h2>
        <Meters seen={{ now, points }} />
      </Card>
      <Figures>
        <Figure label="CPU, short only">{show(last?.cpu, fine)}</Figure>
        <Figure label="Memory, short only">{show(last?.memory, size)}</Figure>
        <Figure label="Visits a second">{show(last?.visits, rate)}</Figure>
      </Figures>
      <Chart
        title="CPU"
        about={`Share of ${now.cores === 1 ? 'the one core' : `all ${count(now.cores)} cores`}.`}
        points={points}
        series={[
          { name: 'cpu', label: 'short', color: 'var(--bar)' },
          { name: 'machineCpu', label: 'Whole machine', color: 'var(--mut)' },
        ]}
        format={fine}
      />
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(400px,100%),1fr))] gap-5">
        <Chart title="Memory" about="Only short." points={points} series={[{ name: 'memory', label: 'short', color: 'var(--bar)' }]} format={size} />
        <Chart title="Visits a second" points={points} series={[{ name: 'visits', label: 'Visits a second', color: 'var(--bar)' }]} format={rate} />
      </div>
      <Card component="section" pb={8}>
        <h2 className="mb-1 text-base font-semibold">Data</h2>
        <ul className="divide-y divide-line">
          <Line name="Links and accounts">{size(now.databaseBytes)}</Line>
          <Line name="Click history">{size(now.historyBytes)}</Line>
          <Line name="Clicks lost to a slow disk">{count(now.clicksDropped)}</Line>
          <Line name="Server started">{relative(now.startedAt)}</Line>
        </ul>
      </Card>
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
      <h2 className="text-base font-semibold">{title}</h2>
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
