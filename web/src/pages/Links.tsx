import { ActionIcon, Button, Card, SegmentedControl, Select, Table, TextInput } from '@mantine/core';
import { useInfiniteQuery, useQuery } from '@connectrpc/connect-query';
import { keepPreviousData } from '@tanstack/react-query';
import { useDebouncedValue } from '@mantine/hooks';
import { getRouteApi, Link as To } from '@tanstack/react-router';
import { useEffect, useRef, useState } from 'react';
import { methods } from '../api';
import type { Link } from '../gen/short_pb';
import { bare, count, day, plural } from '../lib/format';
import { drop, useWaiting, type Waiting } from '../queue';
import { EditLink } from '../ui/EditLink';
import { Icon } from '../ui/icons';
import { LinkForm } from '../ui/LinkForm';
import { Await, Figure, Figures, Heading, Name, Page, Pill, type Tone } from '../ui/parts';
import { QrModal, type QrOf } from '../ui/Qr';
import { ServerUse } from '../ui/ServerUse';
import { useMay } from '../ui/role';
import { copy } from '../ui/tell';

const route = getRouteApi('/app/in/app');

export interface LinksSearch {
  q?: string;
  show?: 'active' | 'expired' | 'blocked';
  sort?: 'clicks';
  /** The link being changed. */
  edit?: string;
}

function status(l: Link): [string, Tone] {
  if (l.status === 'blocked') return ['Blocked', 'bad'];
  // A link's end is the first moment it does not work.
  if (l.status === 'expired') return [`Expired ${day(l.expiresAt - 1n)}`, 'off'];
  if (l.expiresAt) return [`Expires ${day(l.expiresAt - 1n)}`, 'warn'];
  return l.hasPassword ? ['Password', 'off'] : ['Active', 'good'];
}

/** Clicks a day, small enough for a table. */
function Spark({ days }: { days: bigint[] }) {
  const n = days.map(Number);
  const max = Math.max(...n, 0);
  const bars = n.map((v, i) => {
    const h = v && Math.max(1.5, (v / max) * 24);
    return v ? `M${(i + 14 - n.length) * 6} 26v-${h.toFixed(1)}h4v${h.toFixed(1)}z` : '';
  });
  return (
    <svg
      width={82}
      height={26}
      viewBox="0 0 82 26"
      role="img"
      aria-label={`${plural(
        n.reduce((a, b) => a + b, 0),
        'click',
      )} in the last 14 days`}
    >
      <path d={max ? bars.join('') : 'M0 25h82v1h-82z'} fill={max ? 'var(--bar)' : 'var(--edge)'} />
    </svg>
  );
}

const name = (l: Link) => `${l.host}/${l.code}`;

const Address = ({ link }: { link: Link }) => (
  <div className="min-w-0">
    <To
      to="/app/links/$id"
      params={{ id: String(link.id) }}
      className={`text-[15px] hover:underline ${link.status === 'active' ? '' : 'opacity-75'}`}
    >
      <Name of={link} />
    </To>
    <span className="mt-0.5 block truncate text-sm font-normal text-mut" title={link.url}>
      {bare(link.url)}
    </span>
  </div>
);

export function Links() {
  const search = route.useSearch();
  const navigate = route.useNavigate();
  const change = (s: LinksSearch) => navigate({ search: { ...search, ...s }, replace: true });
  const [typed, setTyped] = useState(search.q ?? '');
  const [query] = useDebouncedValue(typed.trim(), 250);
  const sent = useRef(search.q ?? '');
  useEffect(() => {
    if (query === sent.current) return;
    sent.current = query;
    void change({ q: query || undefined });
  }, [query]);
  // The search in the header asks through the address.
  useEffect(() => {
    const asked = search.q ?? '';
    if (asked === sent.current) return;
    sent.current = asked;
    setTyped(asked);
  }, [search.q]);

  const may = useMay();
  const [made, setMade] = useState<Link>();
  const [qr, setQr] = useState<QrOf>();
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const overview = useQuery(methods.getOverview);
  const links = useInfiniteQuery(
    methods.listLinks,
    { query, status: search.show ?? '', sort: search.sort ?? '', limit: 50, cursor: '' },
    {
      pageParamKey: 'cursor',
      getNextPageParam: (p) => p.next || undefined,
      placeholderData: keepPreviousData,
      meta: { passing: !!query },
    },
  );
  const waiting = useWaiting();
  const asked = !!(query || search.show);
  const rows = links.data?.pages.flatMap((p) => p.links) ?? [];
  const mine = asked ? [] : waiting;
  const o = overview.data;

  const buttons = (l: Link, phone = false) => (
    <>
      {l.status === 'active' && (
        <ActionIcon onClick={() => copy(l.shortUrl, name(l))} aria-label={`Copy ${name(l)}`}>
          <Icon name="copy" />
        </ActionIcon>
      )}
      {l.status === 'active' && !phone && (
        <ActionIcon onClick={() => setQr(l)} aria-label={`QR code for ${name(l)}`}>
          <Icon name="qr" />
        </ActionIcon>
      )}
      {may.edit && (
        <ActionIcon onClick={() => change({ edit: String(l.id) })} aria-label={`Edit ${name(l)}`}>
          <Icon name="edit" />
        </ActionIcon>
      )}
    </>
  );

  return (
    <Page>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Heading title="Links" />
        <Button component={To} to="/app/import" variant="default" leftSection={<Icon name={may.edit ? 'upload' : 'download'} size={18} />}>
          {may.edit ? 'Import or export' : 'Export'}
        </Button>
      </div>
      {may.edit && site.data && <LinkForm key={site.data.host} main={site.data.host} onMade={setMade} />}
      {made && (
        <Card
          component="section"
          aria-label="Your new link"
          py={16}
          px={20}
          className="flex-row! flex-wrap items-center gap-x-6 gap-y-4 [--card-edge:var(--good)]"
        >
          <span className="text-xl" role="status">
            <Name of={made} />
          </span>
          <div className="flex gap-2.5">
            <Button variant="ink" leftSection={<Icon name="copy" />} onClick={() => copy(made.shortUrl, name(made))}>
              Copy
            </Button>
            <Button variant="default" leftSection={<Icon name="qr" />} onClick={() => setQr(made)}>
              QR code
            </Button>
            <ActionIcon onClick={() => setMade(undefined)} aria-label="Dismiss">
              <Icon name="close" />
            </ActionIcon>
          </div>
        </Card>
      )}
      {may.administer && <ServerUse />}
      <Await query={links}>
        {() =>
          !asked && !rows.length && !mine.length ? (
            <Card className="items-center px-6! py-12! text-center">
              <p className="font-head text-xl font-semibold">Nothing here yet</p>
              <p className="mt-2 max-w-[480px] text-mut">
                {may.edit
                  ? 'Paste a long link above and press Shorten. It shows up here with its clicks, and you can change where it goes at any time.'
                  : 'The links your team creates show up here with their clicks.'}
              </p>
            </Card>
          ) : (
            <div className="flex flex-col gap-5">
              <Figures>
                <Figure label="Links">{o ? count(o.links) : '…'}</Figure>
                <Figure label="Clicks, last 30 days">{o ? count(o.clicks30d) : '…'}</Figure>
                <Figure label="Most clicked" title={o?.topLink}>
                  {o ? o.topLink.slice(o.topLink.indexOf('/')) || 'None yet' : '…'}
                </Figure>
                <Figure label="Blocked">{o ? count(o.blocked) : '…'}</Figure>
              </Figures>
              <Card px={0} py={0} className="overflow-hidden">
                <div className="flex flex-wrap items-center gap-3 border-b border-line p-3 sm:px-4">
                  <TextInput
                    type="search"
                    aria-label="Search links"
                    placeholder="Search links and destinations"
                    className="flex-[1_1_260px]"
                    leftSection={<Icon name="search" />}
                    leftSectionWidth={44}
                    value={typed}
                    onChange={(e) => setTyped(e.currentTarget.value)}
                  />
                  <SegmentedControl
                    aria-label="Show"
                    value={search.show ?? 'all'}
                    onChange={(v) => change({ show: v === 'all' ? undefined : (v as LinksSearch['show']) })}
                    data={[
                      { value: 'all', label: 'All' },
                      { value: 'active', label: 'Active' },
                      { value: 'expired', label: 'Expired' },
                      { value: 'blocked', label: 'Blocked' },
                    ]}
                  />
                  <Select
                    aria-label="Sort by"
                    w={170}
                    value={search.sort ?? 'newest'}
                    onChange={(v) => change({ sort: v === 'clicks' ? 'clicks' : undefined })}
                    data={[
                      { value: 'newest', label: 'Newest first' },
                      { value: 'clicks', label: 'Most clicks' },
                    ]}
                  />
                </div>
                {!rows.length && !mine.length ? (
                  <p className="px-5 py-12 text-center">
                    No links match.{' '}
                    <button
                      type="button"
                      className="min-h-11 font-semibold underline"
                      onClick={() => {
                        setTyped('');
                        void change({ q: undefined, show: undefined });
                      }}
                    >
                      Show all links
                    </button>
                  </p>
                ) : (
                  <div aria-busy={links.isPlaceholderData} className="aria-busy:opacity-60">
                    <Table layout="fixed" highlightOnHover highlightOnHoverColor="var(--bg)" visibleFrom="sm">
                      <Table.Thead>
                        <Table.Tr>
                          <Table.Th w="32%">Link and destination</Table.Th>
                          <Table.Th w="20%">Status</Table.Th>
                          <Table.Th w="12%">Last 14 days</Table.Th>
                          <Table.Th w="9%" ta="right">
                            Clicks
                          </Table.Th>
                          <Table.Th w="10%">Created</Table.Th>
                          <Table.Th w="17%" aria-label="Actions" />
                        </Table.Tr>
                      </Table.Thead>
                      <Table.Tbody>
                        {mine.map((w) => (
                          <Table.Tr key={w.id}>
                            <Table.Td colSpan={5}>
                              <WaitingLink link={w} />
                            </Table.Td>
                            <Table.Td ta="right">
                              <DropWaiting link={w} />
                            </Table.Td>
                          </Table.Tr>
                        ))}
                        {rows.map((l) => {
                          const [note, tone] = status(l);
                          return (
                            <Table.Tr key={String(l.id)}>
                              <Table.Th scope="row" className="bg-transparent! text-ink!">
                                <Address link={l} />
                              </Table.Th>
                              <Table.Td>
                                <Pill tone={tone}>{note}</Pill>
                              </Table.Td>
                              <Table.Td>
                                <Spark days={l.recent} />
                              </Table.Td>
                              <Table.Td ta="right" className="font-semibold tabular-nums">
                                {count(l.clicks)}
                              </Table.Td>
                              <Table.Td c="dimmed">{day(l.createdAt)}</Table.Td>
                              <Table.Td ta="right">
                                <div className="inline-flex text-mut">{buttons(l)}</div>
                              </Table.Td>
                            </Table.Tr>
                          );
                        })}
                      </Table.Tbody>
                    </Table>
                    <ul className="divide-y divide-line pr-1 pl-4 sm:hidden">
                      {mine.map((w) => (
                        <li key={w.id} className="flex items-center gap-2 py-3.5">
                          <div className="min-w-0 flex-1">
                            <WaitingLink link={w} />
                          </div>
                          <DropWaiting link={w} />
                        </li>
                      ))}
                      {rows.map((l) => {
                        const [note, tone] = status(l);
                        return (
                          <li key={String(l.id)} className="flex items-center gap-2 py-3.5">
                            <div className="min-w-0 flex-1">
                              <Address link={l} />
                              <div className="mt-1 flex flex-wrap items-center gap-x-3.5 gap-y-0.5 text-[15px]">
                                <strong>{plural(l.clicks, 'click')}</strong>
                                <Pill tone={tone}>{note}</Pill>
                              </div>
                            </div>
                            <div className="flex flex-col text-mut">{buttons(l, true)}</div>
                          </li>
                        );
                      })}
                    </ul>
                  </div>
                )}
              </Card>
              {links.hasNextPage && (
                <Button variant="default" className="self-center" loading={links.isFetchingNextPage} onClick={() => links.fetchNextPage()}>
                  Show more links
                </Button>
              )}
            </div>
          )
        }
      </Await>
      <EditLink
        id={may.edit ? search.edit : undefined}
        known={rows.find((l) => String(l.id) === search.edit)}
        onClose={() => change({ edit: undefined })}
        onDeleted={(l) => made?.id === l.id && setMade(undefined)}
      />
      <QrModal of={qr} onClose={() => setQr(undefined)} />
    </Page>
  );
}

const WaitingLink = ({ link }: { link: Waiting }) => (
  <div className="min-w-0">
    <span className="flex flex-wrap items-center gap-3">
      <span className="code text-base text-mut">
        {link.host}/{link.alias || '…'}
      </span>
      <Pill tone={link.problem ? 'bad' : 'warn'}>{link.problem ? 'Not created' : 'Waiting'}</Pill>
    </span>
    <span className="mt-1 block truncate text-sm text-mut" title={link.url}>
      {bare(link.url)}
    </span>
    {link.problem && <p className="mt-1 font-semibold text-bad">{link.problem}</p>}
  </div>
);

const DropWaiting = ({ link }: { link: Waiting }) => (
  <ActionIcon onClick={() => drop(link.id)} aria-label={`Remove the waiting link to ${bare(link.url)}`}>
    <Icon name="trash" />
  </ActionIcon>
);
