import { Button, Card, SegmentedControl, TextInput } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { type ReactNode, useState } from 'react';
import { api, methods, refresh, refreshLinks, useAction } from '../api';
import { text, useFields } from '../form';
import type { Checker, ReviewedLink, SiteRule, Suspended } from '../gen/short_pb';
import { bare, count, plural, relative } from '../lib/format';
import { Icon } from '../ui/icons';
import { Await, Heading, Page, Pill, Rows } from '../ui/parts';
import { tell } from '../ui/tell';

const reload = () => Promise.all([refresh(methods.getSafety, methods.getAccount), refreshLinks()]);
const hostOf = (url: string) => new URL(url).hostname;

const Section = ({ title, about, children }: { title: string; about?: ReactNode; children: ReactNode }) => (
  <section aria-label={title} className="mt-3 flex flex-col gap-3.5">
    <div>
      <h2 className="font-head text-lg font-bold">{title}</h2>
      {about && <p className="max-w-[640px] text-[15px] text-mut">{about}</p>}
    </div>
    {children}
  </section>
);

/** What only the server's admin sees: reports, and where links may lead. */
export function Safety() {
  const safety = useQuery(methods.getSafety);
  const [found, setFound] = useState<ReviewedLink>();
  const find = useFields({
    initial: { shortUrl: '' },
    check: (v) => ({ shortUrl: v.shortUrl.trim() ? '' : 'Enter a short link.' }),
    rename: (f) => (f === 'short_url' ? 'shortUrl' : f),
    save: async (v) => {
      setFound(undefined);
      setFound(await api.findLink(v));
    },
  });
  return (
    <Page>
      <Heading title="Safety">
        Anyone can add + to the end of a short link to see where it leads, and report it from there.
      </Heading>
      <Await query={safety}>
        {({ links, sites, suspended, checkers }) => (
          <>
            <Section title="Reported links">
              {links.length ? (
                <Rows label="Reported links">
                  {links.map((r) => (
                    <Reviewed key={String(r.link?.id)} of={r} />
                  ))}
                </Rows>
              ) : (
                <Card py={18}>Nobody has reported a link.</Card>
              )}
            </Section>
            <Section title="Find a link" about="Block any link of this server, whoever made it.">
              <form {...find.props} className="max-w-[640px]" aria-label="Find a link">
                <find.form.Field name="shortUrl">
                  {(f) => (
                    <TextInput
                      {...text(f)}
                      label="Short link"
                      autoComplete="off"
                      autoCapitalize="none"
                      inputContainer={(input) => (
                        <div className="flex flex-wrap gap-2.5">
                          <div className="min-w-0 flex-[999_1_220px]">{input}</div>
                          <find.form.Subscribe selector={(s) => s.isSubmitting}>
                            {(busy) => (
                              <Button type="submit" h={48} className="flex-auto" loading={busy}>
                                Find
                              </Button>
                            )}
                          </find.form.Subscribe>
                        </div>
                      )}
                    />
                  )}
                </find.form.Field>
              </form>
              {found && (
                <Rows label="Found link">
                  <Reviewed of={found} changed={() => setFound(undefined)} />
                </Rows>
              )}
            </Section>
            <Sites sites={sites} />
            {suspended.length > 0 && (
              <Section title="Suspended accounts" about="They can’t sign in or use the API, and none of their links open.">
                <Rows label="Suspended accounts">
                  {suspended.map((s) => (
                    <Out key={String(s.id)} account={s} />
                  ))}
                </Rows>
              </Section>
            )}
            <Section title="What links are checked against" about="When a link is made or changed, and again whenever a list changes.">
              {checkers.length ? (
                <Rows label="What links are checked against">
                  {checkers.map((c) => (
                    <Check key={c.name + c.url} checker={c} />
                  ))}
                </Rows>
              ) : (
                <Card py={18} className="[--card-edge:var(--bad)]">
                  Nothing but your own rules. Set BLOCKLIST_URL or SAFE_BROWSING_KEY on the server.
                </Card>
              )}
            </Section>
          </>
        )}
      </Await>
    </Page>
  );
}

function Reviewed({ of: r, changed }: { of: ReviewedLink; changed?: () => void }) {
  const link = r.link;
  const act = useAction(async ({ run, said, undo }: { run: () => Promise<unknown>; said: string; undo?: () => Promise<unknown> }) => {
    await run();
    await reload();
    tell(said, undo && (() => act.mutate({ run: undo, said: 'Undone' })));
    changed?.();
  });
  if (!link) return null;
  const { id } = link;
  const name = `${link.host}/${link.code}`;
  const urls = [...new Set([link.url, ...link.targets.map((t) => t.url)])];
  const hosts = [...new Set(urls.map(hostOf))];
  const button = { variant: 'default', disabled: act.isPending } as const;
  return (
    <li className="flex flex-col gap-3 py-4">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        <h3 className="code text-base">{name}</h3>
        {r.reports > 0n && <Pill tone="warn">{plural(r.reports, 'report')}</Pill>}
        {link.status === 'blocked' && <Pill tone="bad">{r.byAdmin ? 'Blocked by an admin' : 'Blocked by a list'}</Pill>}
      </div>
      <ul aria-label={`Where ${name} leads`} className="flex flex-col gap-1">
        {urls.map((u) => (
          // Not a link: nobody should open these by mistake.
          <li key={u} className="[overflow-wrap:anywhere]">
            {u}
          </li>
        ))}
      </ul>
      <p className="text-[15px] text-mut">
        Made {relative(link.createdAt)} by {r.owner || 'a visitor without an account'}. {plural(link.clicks, 'click')}.
        {r.reports > 0n && ` Last reported ${relative(r.reportedAt)}.`}
      </p>
      <div className="flex flex-wrap gap-2.5">
        {!r.byAdmin && (
          <Button
            variant="ink"
            disabled={act.isPending}
            onClick={() =>
              act.mutate({
                run: () => api.reviewLink({ id, block: true }),
                said: `Blocked ${name}`,
                undo: () => api.reviewLink({ id, block: false }),
              })
            }
          >
            Block link
          </Button>
        )}
        {r.byAdmin && (
          <Button {...button} onClick={() => act.mutate({ run: () => api.reviewLink({ id, block: false }), said: `Unblocked ${name}` })}>
            Unblock link
          </Button>
        )}
        {!r.byAdmin && r.reports > 0n && (
          <Button {...button} onClick={() => act.mutate({ run: () => api.reviewLink({ id, block: false }), said: `Dismissed the reports of ${name}` })}>
            Dismiss
          </Button>
        )}
        {hosts.length === 1 && (
          <Button
            {...button}
            onClick={() =>
              act.mutate({
                run: () => api.setSite({ host: hosts[0], rule: 'block' }),
                said: `Blocked every link to ${hosts[0]}`,
                undo: () => api.setSite({ host: hosts[0], rule: '' }),
              })
            }
          >
            Block {hosts[0]}
          </Button>
        )}
        {r.ownerId > 0n && !r.ownerIsAdmin && (
          <Button
            {...button}
            onClick={() =>
              act.mutate({
                run: () => api.suspendAccount({ userId: r.ownerId, suspend: true }),
                said: `Suspended ${r.owner}`,
                undo: () => api.suspendAccount({ userId: r.ownerId, suspend: false }),
              })
            }
          >
            Suspend account
          </Button>
        )}
      </div>
    </li>
  );
}

function Sites({ sites }: { sites: SiteRule[] }) {
  const [rule, setRule] = useState('block');
  const { form, props } = useFields({
    initial: { host: '' },
    check: (v) => ({ host: v.host.trim() ? '' : 'Enter a site, like example.com.' }),
    save: async (v, reset) => {
      await api.setSite({ host: v.host, rule });
      reset();
      await reload();
    },
  });
  return (
    <Section title="Sites" about="Your rules win over the lists, and count for every name below a site. Allow one that a list blocks by mistake.">
      <form {...props} className="flex max-w-[640px] flex-col gap-3" aria-label="Add a rule for a site">
        <form.Field name="host">
          {(f) => <TextInput {...text(f)} label="Site" placeholder="example.com" autoComplete="off" autoCapitalize="none" />}
        </form.Field>
        <div className="flex flex-wrap items-center gap-3">
          <SegmentedControl
            aria-label="Links to this site"
            value={rule}
            onChange={setRule}
            data={[
              { value: 'block', label: 'Block' },
              { value: 'allow', label: 'Allow' },
            ]}
          />
          <form.Subscribe selector={(s) => s.isSubmitting}>
            {(busy) => (
              <Button type="submit" loading={busy}>
                Add rule
              </Button>
            )}
          </form.Subscribe>
        </div>
      </form>
      {sites.length > 0 && (
        <Rows label="Sites">
          {sites.map((s) => (
            <Site key={s.host} site={s} />
          ))}
        </Rows>
      )}
    </Section>
  );
}

function Site({ site: s }: { site: SiteRule }) {
  const set = useAction(async (rule: string) => {
    await api.setSite({ host: s.host, rule });
    await reload();
    if (!rule) tell(`Removed the rule for ${s.host}`, () => set.mutate(s.allowed ? 'allow' : 'block'));
  });
  return (
    <li className="flex flex-wrap items-center gap-x-3 gap-y-1 py-2.5">
      <span className="code min-w-0">{s.host}</span>
      <Pill tone={s.allowed ? 'good' : 'bad'}>{s.allowed ? 'Allowed' : 'Blocked'}</Pill>
      <Button
        variant="subtle"
        c="var(--bad)"
        px={12}
        className="ml-auto"
        leftSection={<Icon name="trash" />}
        loading={set.isPending}
        onClick={() => set.mutate('')}
        aria-label={`Remove the rule for ${s.host}`}
      >
        Remove
      </Button>
    </li>
  );
}

function Out({ account: a }: { account: Suspended }) {
  const back = useAction(async () => {
    await api.suspendAccount({ userId: a.id, suspend: false });
    await reload();
    tell(`${a.email} can use the server again`);
  });
  return (
    <li className="flex flex-wrap items-center justify-between gap-3 py-3">
      <div className="min-w-0">
        <div className="font-semibold [overflow-wrap:anywhere]">{a.email}</div>
        <div className="text-[15px] text-mut">{plural(a.links, 'link')}</div>
      </div>
      <Button variant="default" loading={back.isPending} onClick={() => back.mutate()}>
        Lift suspension
      </Button>
    </li>
  );
}

const Check = ({ checker: c }: { checker: Checker }) => (
  <li className="flex flex-wrap items-center gap-x-3 gap-y-1 py-3">
    <div className="min-w-0 flex-1">
      <div className="font-semibold [overflow-wrap:anywhere]">{c.name}</div>
      <div className="text-[15px] text-mut [overflow-wrap:anywhere]">
        {c.entries > 0n && `${count(c.entries)} ${c.entries === 1n ? 'entry' : 'entries'}. `}
        {c.checkedAt > 0n && `Up to date ${relative(c.checkedAt)}. `}
        {c.url && bare(c.url)}
      </div>
    </div>
    <Pill tone={c.failing ? (c.entries ? 'warn' : 'bad') : c.url && !c.checkedAt ? 'warn' : 'good'}>
      {c.failing ? 'Can’t be reached' : c.url && !c.checkedAt ? 'Downloading' : 'On'}
    </Pill>
  </li>
);
