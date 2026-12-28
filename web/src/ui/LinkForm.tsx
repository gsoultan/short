import { Button, Card, PasswordInput, Select, TextInput } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { useDisclosure, useNetwork } from '@mantine/hooks';
import { useId } from 'react';
import { api, methods, refreshLinks } from '../api';
import { useDevice } from '../device';
import { problem, text, useFields } from '../form';
import type { Link } from '../gen/short_pb';
import { aliasProblem, urlProblem } from '../lib/check';
import { endOf, today } from '../lib/format';
import { useQueue } from '../queue';
import { Icon } from './icons';
import { tell } from './tell';

export const PERIODS = [
  { value: '0', label: 'Never' },
  { value: '1', label: 'After 24 hours' },
  { value: '7', label: 'After 7 days' },
  { value: '30', label: 'After 30 days' },
];

/** When a link that works for `days` ends, in seconds; 0 for never. */
export const inDays = (days: string) => (Number(days) ? Math.floor(Date.now() / 1000) + Number(days) * 86_400 : 0);

/** The form above the list. */
export function LinkForm({ main, onMade }: { main: string; onMade: (link: Link) => void }) {
  const [open, options] = useDisclosure();
  const panel = useId();
  const { online } = useNetwork();
  const keeps = useDevice((s) => s.offline);
  const add = useQueue((s) => s.add);
  const domains = useQuery(methods.listDomains);
  const hosts = [main, ...(domains.data?.domains ?? []).filter((d) => d.verified).map((d) => d.host)];

  const { form, props } = useFields({
    initial: { url: '', alias: '', host: main, until: '0', day: '', password: '' },
    check: (v) => {
      const problems = {
        alias: aliasProblem(v.alias.trim()),
        day: v.until !== 'date' ? '' : endOf(v.day) * 1000 > Date.now() ? '' : 'Choose the last day this link should work.',
      };
      if (problems.alias || problems.day) options.open();
      return { url: urlProblem(v.url), ...problems };
    },
    rename: (f, v) => {
      if (f !== 'url') options.open();
      return f === 'expires_at' && v.until === 'date' ? 'day' : f;
    },
    save: async (v, reset) => {
      const expiresAt = v.until === 'date' ? endOf(v.day) : inDays(v.until);
      const link = { url: v.url.trim(), alias: v.alias.trim(), host: v.host, password: v.password };
      if (!online && keeps) {
        add({ ...link, expiresAt });
        tell('Saved. It’s created when you reconnect.');
      } else {
        onMade(await api.shortenLink({ ...link, expiresAt: BigInt(expiresAt) }));
        void refreshLinks();
      }
      reset();
      options.close();
    },
  });

  return (
    <Card component="form" {...props} px={20} aria-label="Shorten a link">
      <form.Field name="url">
        {(f) => (
          <div className="flex flex-wrap items-end gap-2.5">
            <TextInput
              {...text(f)}
              label="Paste a long link"
              type="url"
              inputMode="url"
              autoComplete="off"
              placeholder="https://"
              className="min-w-0 flex-[999_1_280px]"
              styles={{ input: { '--input-height': '52px' } as object }}
              inputContainer={(input) => (
                <div className="flex flex-wrap gap-2.5">
                  <div className="min-w-0 flex-[999_1_280px]">{input}</div>
                  <Button
                    variant="default"
                    h={52}
                    className="flex-auto"
                    aria-expanded={open}
                    aria-controls={panel}
                    rightSection={<Icon name="down" size={18} />}
                    onClick={options.toggle}
                  >
                    Options
                  </Button>
                  <form.Subscribe selector={(s) => s.isSubmitting}>
                    {(busy) => (
                      <Button type="submit" h={52} px={28} className="flex-auto" loading={busy}>
                        Shorten
                      </Button>
                    )}
                  </form.Subscribe>
                </div>
              )}
            />
          </div>
        )}
      </form.Field>
      <div id={panel} hidden={!open} className="grid grid-cols-[repeat(auto-fit,minmax(min(200px,100%),1fr))] items-start gap-x-5 gap-y-4 pt-4">
        <form.Field name="host">
          {(f) => (
            <Select label="Domain" data={hosts} value={f.state.value} onChange={(v) => f.handleChange(v ?? main)} error={problem(f)} />
          )}
        </form.Field>
        <form.Field name="alias">
          {(f) => (
            <TextInput
              {...text(f)}
              label="Custom ending"
              placeholder="random"
              autoComplete="off"
              autoCapitalize="none"
              leftSection={<span className="code">/</span>}
              leftSectionWidth={28}
            />
          )}
        </form.Field>
        <form.Field name="until">
          {(f) => (
            <Select
              label="Stops working"
              data={[...PERIODS, { value: 'date', label: 'On a date' }]}
              value={f.state.value}
              onChange={(v) => f.handleChange(v ?? '0')}
            />
          )}
        </form.Field>
        <form.Subscribe selector={(s) => s.values.until === 'date'}>
          {(on) =>
            on && <form.Field name="day">{(f) => <TextInput {...text(f)} label="Last day" type="date" min={today()} />}</form.Field>
          }
        </form.Subscribe>
        <form.Field name="password">
          {(f) => <PasswordInput {...text(f)} label="Password" placeholder="None" autoComplete="new-password" />}
        </form.Field>
      </div>
    </Card>
  );
}
