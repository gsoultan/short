import { Button, Card, SegmentedControl, Select, Switch } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { useMediaQuery } from '@mantine/hooks';
import { Link as To } from '@tanstack/react-router';
import type { ReactNode } from 'react';
import { api, forget, keepOffline, methods, refresh, useAction } from '../api';
import { type Look, useDevice, useLook } from '../device';
import { dropMine, useWaiting } from '../queue';
import { Await, Heading, Page } from '../ui/parts';
import { tell } from '../ui/tell';

const Section = ({ title, children }: { title: string; children: ReactNode }) => (
  <Card component="section" pt={18} pb={4}>
    <h2 className="mb-3.5 font-head text-lg font-bold">{title}</h2>
    {children}
  </Card>
);

const Row = ({ name, about, children }: { name: string; about: ReactNode; children?: ReactNode }) => (
  <div className="flex flex-wrap items-center justify-between gap-x-10 gap-y-3 border-t border-line py-[18px]">
    <div className="max-w-[560px] flex-[1_1_300px]">
      <div className="font-semibold">{name}</div>
      <div className="text-[15px] text-mut">{about}</div>
    </div>
    {children}
  </div>
);

const PERIODS = [
  { value: '90', label: '90 days' },
  { value: '365', label: '1 year' },
  { value: '730', label: '2 years' },
];

export function Settings() {
  const [look] = useLook();
  const { offline, installer, set } = useDevice();
  const installed = useMediaQuery('(display-mode: standalone)', false, { getInitialValueInEffect: false });
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const account = useQuery(methods.getAccount);
  const waiting = useWaiting().length;

  const keep = useAction(async (days: string) => {
    await api.updateSettings({ retentionDays: Number(days) });
    await refresh(methods.getAccount);
    tell(`Keeping clicks for ${PERIODS.find((p) => p.value === days)?.label}`);
  });
  const leave = useAction(async () => {
    await api.signOut({});
    await dropMine();
    await forget();
    // A full load, so nothing of this account stays in memory.
    location.assign('/');
  });
  const install = useAction(async () => {
    // The offer can be used once.
    const choice = await installer?.prompt();
    set({ installer: undefined });
    if (choice?.outcome === 'accepted') tell('Installed on this device');
  });

  return (
    <Page>
      <Heading title="Settings" />
      <Section title="This device">
        <Row name="Look" about="Applies to this device only.">
          <SegmentedControl
            aria-label="Look"
            value={look}
            onChange={(v) => set({ look: v as Look })}
            data={[
              { value: 'light', label: 'Light' },
              { value: 'dark', label: 'Dark' },
            ]}
          />
        </Row>
        <Row
          name="Install the app"
          about={
            installed || installer
              ? 'Opens from your home screen or dock, in its own window.'
              : 'Your browser’s menu has Install or Add to Home Screen when it can do this.'
          }
        >
          {(installed || installer) && (
            <Button variant="default" disabled={installed} onClick={() => install.mutate()}>
              {installed ? 'Installed' : 'Install'}
            </Button>
          )}
        </Row>
        <Row name="Work offline" about="Keeps your list on this device. Links you add offline are created when you reconnect.">
          <Switch
            aria-label="Work offline"
            checked={offline}
            onChange={(e) => {
              const on = e.currentTarget.checked;
              set({ offline: on });
              void keepOffline(on);
            }}
          />
        </Row>
      </Section>
      <Section title="Links">
        <Row name="Domains" about={`Short links start with ${site.data?.host ?? 'this server’s domain'}, or with a domain of your own.`}>
          <Button component={To} to="/app/domains" variant="default">
            Manage domains
          </Button>
        </Row>
        <Row name="Keep click history for" about="Clicks are deleted at this age. A change counts for clicks from then on, and each link’s total stays.">
          <Await query={account}>
            {(a) => (
              <Select
                aria-label="Keep click history for"
                w={150}
                data={PERIODS}
                disabled={keep.isPending}
                value={String(a.retentionDays)}
                onChange={(v) => v && v !== String(a.retentionDays) && keep.mutate(v)}
              />
            )}
          </Await>
        </Row>
      </Section>
      <Section title="Account">
        <Row
          name="Signed in"
          about={
            <>
              {account.data?.email}
              {waiting > 0 && <span className="block text-bad">Links still waiting to be created are lost when you sign out.</span>}
            </>
          }
        >
          <Button variant="default" loading={leave.isPending} onClick={() => leave.mutate()}>
            Sign out
          </Button>
        </Row>
      </Section>
    </Page>
  );
}
