import { ActionIcon, Button, Card, TextInput } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { api, methods, refresh, useAction } from '../api';
import { text, useFields } from '../form';
import type { Domain } from '../gen/short_pb';
import { plural, relative } from '../lib/format';
import { Icon } from '../ui/icons';
import { Await, Heading, Page, Pill } from '../ui/parts';
import { For } from '../ui/role';
import { copy, tell } from '../ui/tell';

export const Domains = () => (
  <For may="connect">
    <DomainsPage />
  </For>
);

function DomainsPage() {
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const domains = useQuery(methods.listDomains);
  const main = site.data?.host ?? '…';
  const example = domains.data?.domains[0]?.host ?? 'go.example.com';
  const { form, props } = useFields({
    initial: { host: '' },
    check: (v) => ({ host: v.host.trim() ? '' : 'Enter a domain, like go.example.com.' }),
    save: async (v, reset) => {
      await api.addDomain({ host: v.host });
      reset();
      await refresh(methods.listDomains);
    },
  });
  return (
    <Page>
      <Heading title="Domains">
        Use your own domain for short links. The same ending can exist on each domain, so {main}/launch and {example}/launch are two
        links.
      </Heading>
      <form {...props} className="max-w-[640px]" aria-label="Add a domain">
        <form.Field name="host">
          {(f) => (
            <TextInput
              {...text(f)}
              label="Your domain"
              placeholder="go.example.com"
              autoComplete="off"
              autoCapitalize="none"
              inputContainer={(input) => (
                <div className="flex flex-wrap gap-2.5">
                  <div className="min-w-0 flex-[999_1_220px]">{input}</div>
                  <form.Subscribe selector={(s) => s.isSubmitting}>
                    {(busy) => (
                      <Button type="submit" h={48} className="flex-auto" loading={busy}>
                        Add domain
                      </Button>
                    )}
                  </form.Subscribe>
                </div>
              )}
            />
          )}
        </form.Field>
      </form>
      {site.data && (
        <Card component="section" py={18} aria-label={main}>
          <div className="flex min-h-11 flex-wrap items-center gap-x-4 gap-y-2">
            <h2 className="code text-lg">{main}</h2>
            <Pill tone="good">Working</Pill>
            <span className="text-[15px] text-mut">Comes with this server</span>
          </div>
        </Card>
      )}
      <Await query={domains}>
        {({ domains: list }) => list.map((d) => <One key={String(d.id)} domain={d} main={main} />)}
      </Await>
    </Page>
  );
}

function One({ domain: d, main }: { domain: Domain; main: string }) {
  const check = useAction(async () => {
    const now = await api.checkDomain({ id: d.id });
    await refresh(methods.listDomains);
    if (now.verified) tell(`${d.host} is ready to use`);
  });
  const remove = useAction(async () => {
    await api.removeDomain({ id: d.id });
    tell(`Removed ${d.host}`, () => undo.mutate());
    await refresh(methods.listDomains);
  });
  // Adding it again asks for the same DNS record, which is still there.
  const undo = useAction(async () => {
    const again = await api.addDomain({ host: d.host });
    if (d.verified) await api.checkDomain({ id: again.id });
    await refresh(methods.listDomains);
  });
  const records = [
    ['CNAME', d.host, main.replace(/:\d+$/, '')],
    ['TXT', d.recordName, d.recordValue],
  ] as const;
  return (
    <Card component="section" py={18} className="gap-3.5" aria-label={d.host}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <h2 className="code text-lg">{d.host}</h2>
        <Pill tone={d.verified ? 'good' : 'warn'}>{d.verified ? 'Working' : 'Waiting for DNS'}</Pill>
        {d.verified && <span className="text-[15px] text-mut">{d.links ? plural(d.links, 'link') : 'No links yet'}</span>}
        <Button
          variant="subtle"
          c="var(--bad)"
          px={12}
          className="ml-auto"
          leftSection={<Icon name="trash" />}
          loading={remove.isPending}
          onClick={() => remove.mutate()}
        >
          Remove
        </Button>
      </div>
      {!d.verified && (
        <div className="flex flex-col gap-3.5 border-t border-line pt-4">
          <p>Add these two records where you manage DNS for {d.host}. Changes can take an hour to show up.</p>
          <ul className="flex flex-col gap-2.5">
            {records.map(([type, name, value]) => (
              <li key={type} className="flex items-center gap-3 rounded-[10px] bg-soft py-3 pr-2 pl-4">
                <dl className="flex min-w-0 flex-1 flex-wrap gap-x-6 gap-y-1.5">
                  <div className="flex-[0_0_76px]">
                    <dt className="text-[13px] text-mut">Type</dt>
                    <dd className="code">{type}</dd>
                  </div>
                  <div className="min-w-0 flex-[1_1_190px]">
                    <dt className="text-[13px] text-mut">Name</dt>
                    <dd className="code">{name}</dd>
                  </div>
                  <div className="min-w-0 flex-[2_1_220px]">
                    <dt className="text-[13px] text-mut">Value</dt>
                    <dd className="code">{value}</dd>
                  </div>
                </dl>
                <ActionIcon onClick={() => copy(value)} aria-label={`Copy the ${type} value`}>
                  <Icon name="copy" />
                </ActionIcon>
              </li>
            ))}
          </ul>
          <p className="text-mut">HTTPS comes from the proxy in front of this server, such as Caddy or Cloudflare Tunnel. Add {d.host} there too.</p>
          <div className="flex flex-wrap items-center gap-x-4 gap-y-2.5">
            <Button variant="ink" leftSection={<Icon name="again" />} loading={check.isPending} onClick={() => check.mutate()}>
              {d.checkedAt ? 'Check again' : 'Check now'}
            </Button>
            <span aria-live="polite" className="text-mut">
              {d.checkedAt ? `Last checked ${relative(d.checkedAt)}. ${d.problem}` : 'Not checked yet.'}
            </span>
          </div>
        </div>
      )}
    </Card>
  );
}
