import { Button, Card, SegmentedControl, Table } from '@mantine/core';
import { BarChart } from '@mantine/charts';
import { useQuery } from '@connectrpc/connect-query';
import { keepPreviousData } from '@tanstack/react-query';
import { getRouteApi, Link as To } from '@tanstack/react-router';
import { useState } from 'react';
import { methods } from '../api';
import type { Link, Share, Stats } from '../gen/short_pb';
import { countryName } from '../lib/countries';
import { bare, count, percent, plural, utcDay } from '../lib/format';
import { Icon } from '../ui/icons';
import { Await, Back, Figure, Figures, Name, Page } from '../ui/parts';
import { useMay } from '../ui/role';
import { copy } from '../ui/tell';

const route = getRouteApi('/app/in/app/links/$id');

const DEVICES: Record<string, string> = { phone: 'Phone', computer: 'Computer', tablet: 'Tablet', '': 'Unknown' };

export function Clicks() {
  const { id } = route.useParams();
  const may = useMay();
  const [days, setDays] = useState('30');
  const [table, setTable] = useState(false);
  const link = useQuery(methods.getLink, { id: BigInt(id) });
  const stats = useQuery(methods.getStats, { id: BigInt(id), days: Number(days) }, { placeholderData: keepPreviousData });
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  return (
    <Page>
      <Back to="/app" />
      <Await query={link}>
        {(l) => (
          <>
            <div className="-mt-3 flex flex-wrap items-center justify-between gap-x-8 gap-y-4">
              <div className="min-w-0 flex-[1_1_360px]">
                <h1 className="text-[clamp(22px,3vw,26px)] leading-[1.3] tracking-[-0.01em]">
                  <Name of={l} />
                </h1>
                <p className="mt-1 text-[15px] [overflow-wrap:anywhere] text-mut">{bare(l.url)}</p>
              </div>
              <div className="flex flex-wrap gap-2.5">
                <Button variant="ink" leftSection={<Icon name="copy" />} onClick={() => copy(l.shortUrl, `${l.host}/${l.code}`)}>
                  Copy
                </Button>
                {may.edit && (
                  <>
                    <Button component={To} to="/app" search={{ edit: id } as never} variant="default" leftSection={<Icon name="edit" />}>
                      Edit
                    </Button>
                    <Button
                      component={To}
                      to="/app/links/$id/routes"
                      params={{ id } as never}
                      variant="default"
                      leftSection={<Icon name="routes" />}
                    >
                      Where it goes
                    </Button>
                  </>
                )}
              </div>
            </div>
            <div className="flex flex-wrap gap-2.5 sm:justify-end">
              <SegmentedControl
                aria-label="Period"
                value={days}
                onChange={setDays}
                data={['7', '14', '30'].map((value) => ({ value, label: `${value} days` }))}
              />
              <SegmentedControl
                aria-label="Show as"
                value={table ? 'table' : 'chart'}
                onChange={(v) => setTable(v === 'table')}
                data={[
                  { value: 'chart', label: 'Chart' },
                  { value: 'table', label: 'Table' },
                ]}
              />
            </div>
            <Await query={stats}>
              {(s) => <Numbers link={l} stats={s} table={table} knowsCountries={site.data?.knowsCountries ?? true} />}
            </Await>
          </>
        )}
      </Await>
    </Page>
  );
}

function Numbers({ link, stats, table, knowsCountries }: { link: Link; stats: Stats; table: boolean; knowsCountries: boolean }) {
  const days = stats.days.map((d) => ({ day: utcDay(d.start), clicks: Number(d.clicks) }));
  const best = days.reduce<(typeof days)[number] | undefined>((a, d) => (!a || d.clicks > a.clicks ? d : a), undefined);
  const top = stats.countries.find((c) => c.name);
  return (
    <>
      <Figures live>
        <Figure label="Clicks">{count(stats.clicks)}</Figure>
        <Figure label="Visitors">{count(stats.visitors)}</Figure>
        <Figure label="Top country">{top ? countryName(top.name) : knowsCountries ? 'None yet' : 'Not known'}</Figure>
      </Figures>
      <Card component="section" aria-label="Clicks by day">
        {table ? (
          <div className="h-[290px] overflow-y-auto" tabIndex={0} role="group" aria-label="Clicks by day">
            <Table stickyHeader>
              <Table.Thead>
                <Table.Tr>
                  <Table.Th>Day</Table.Th>
                  <Table.Th ta="right">Clicks</Table.Th>
                </Table.Tr>
              </Table.Thead>
              <Table.Tbody>
                {days.toReversed().map((d) => (
                  <Table.Tr key={d.day}>
                    <Table.Td>{d.day}</Table.Td>
                    <Table.Td ta="right" className="tabular-nums">
                      {count(d.clicks)}
                    </Table.Td>
                  </Table.Tr>
                ))}
              </Table.Tbody>
            </Table>
          </div>
        ) : (
          <>
            <p className="mb-3 font-semibold">
              {best?.clicks ? `Busiest day: ${best.day}, ${plural(best.clicks, 'click')}` : 'No clicks in this period'}
            </p>
            <div role="img" aria-label="Column chart of clicks a day. Choose Table for the numbers.">
              <BarChart
                h={250}
                data={days}
                dataKey="day"
                series={[{ name: 'clicks', label: 'Clicks', color: 'var(--bar)' }]}
                gridAxis="x"
                tickLine="none"
                strokeDasharray="0"
                maxBarWidth={32}
                valueFormatter={count}
                barProps={{ radius: [6, 6, 0, 0], isAnimationActive: false }}
                yAxisProps={{ allowDecimals: false, width: 48 }}
                xAxisProps={{ minTickGap: 32 }}
                styles={{ root: { '--chart-grid-color': 'var(--line)', '--chart-text-color': 'var(--mut)' } as object }}
              />
            </div>
          </>
        )}
      </Card>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(220px,100%),1fr))] gap-4">
        <Shares title="Came from" list={stats.referrers} name={(n) => n || 'Typed in or unknown'} />
        <Shares
          title="Countries"
          list={knowsCountries ? stats.countries : []}
          name={(n) => (n ? countryName(n) : 'Unknown')}
          empty={knowsCountries ? undefined : 'This server has no country database. Its README says how to add one.'}
        />
        <Shares title="Devices" list={stats.devices} name={(n) => DEVICES[n] ?? n} />
        <Shares title="Browsers" list={stats.browsers} name={(n) => n || 'Unknown'} />
      </div>
      {link.targets.length > 0 && <Landed link={link} stats={stats} />}
    </>
  );
}

const Bar = ({ part }: { part: number }) => (
  <div className="h-2 rounded bg-soft">
    <div className="h-2 min-w-0.5 rounded bg-bar" style={{ width: `${part * 100}%` }} />
  </div>
);

function Shares({ title, list, name, empty = 'No clicks in this period.' }: { title: string; list: Share[]; name: (n: string) => string; empty?: string }) {
  const top = list.slice(0, 6).map((s) => ({ name: name(s.name), clicks: Number(s.clicks) }));
  const rest = list.slice(6).reduce((n, s) => n + Number(s.clicks), 0);
  if (rest) top.push({ name: 'Others', clicks: rest });
  const max = Math.max(...top.map((s) => s.clicks), 1);
  return (
    <Card component="section" pb={24}>
      <h2 className="mb-3 text-base font-semibold">{title}</h2>
      {top.length ? (
        <ul className="flex flex-col gap-3">
          {top.map((s) => (
            <li key={s.name}>
              <div className="mb-1 flex justify-between gap-3">
                <span className="[overflow-wrap:anywhere]">{s.name}</span>
                <strong className="tabular-nums">{count(s.clicks)}</strong>
              </div>
              <Bar part={s.clicks / max} />
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-mut">{empty}</p>
      )}
    </Card>
  );
}

/** How many people each address of the link got, in the order they are tried. */
function Landed({ link, stats }: { link: Link; stats: Stats }) {
  const isRule = (t: { country?: string; device?: string }) => !!(t.country || t.device);
  const split = link.targets.filter((t) => !isRule(t));
  const all = split.reduce((n, t) => n + (t.weight ?? 1), link.weight || 1);
  const other = (weight: number) => (split.length ? `Everyone else, ${percent(weight, all)} share` : 'Everyone else');
  const got = new Map(stats.targets.map((t) => [t.targetId, t]));
  const row = (id: bigint, who: string, url: string) => ({
    id,
    who,
    url,
    clicks: Number(got.get(id)?.clicks ?? 0n),
    visitors: Number(got.get(id)?.visitors ?? 0n),
  });
  const rows = [
    ...link.targets.filter(isRule).map((t) => {
      const parts = [t.country && countryName(t.country), t.device && DEVICES[t.device]].filter(Boolean) as string[];
      return row(t.id ?? 0n, parts.map((p, i) => (i ? p.toLowerCase() : p)).join(', '), t.url);
    }),
    row(0n, other(link.weight || 1), link.url),
    ...split.map((t) => row(t.id ?? 0n, other(t.weight ?? 1), t.url)),
  ];
  const known = new Set(rows.map((r) => r.id));
  const gone = stats.targets.filter((t) => !known.has(t.targetId));
  if (gone.length) {
    const sum = (k: 'clicks' | 'visitors') => gone.reduce((n, t) => n + Number(t[k]), 0);
    rows.push({ id: -1n, who: 'Addresses since removed', url: '', clicks: sum('clicks'), visitors: sum('visitors') });
  }
  const max = Math.max(...rows.map((r) => r.clicks), 1);
  return (
    <Card component="section" pb={8}>
      <h2 className="text-base font-semibold">Where people landed</h2>
      <ul className="divide-y divide-line">
        {rows.map((r) => (
          <li key={String(r.id)} className="flex flex-wrap items-center gap-x-5 gap-y-1 py-3.5">
            <div className="min-w-0 flex-[2_1_240px]">
              <div className="font-semibold">{r.who}</div>
              <div className="text-sm [overflow-wrap:anywhere] text-mut">{bare(r.url)}</div>
            </div>
            <div className="flex-[2_1_160px]">
              <Bar part={r.clicks / max} />
            </div>
            <div className="ml-auto w-[150px] text-right tabular-nums">
              <strong>{count(r.clicks)}</strong> <span className="text-mut">{percent(r.clicks, Number(stats.clicks))}</span>
              <div className="text-sm text-mut">{plural(r.visitors, 'visitor')}</div>
            </div>
          </li>
        ))}
      </ul>
    </Card>
  );
}
