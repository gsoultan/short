import { Button, Card, PasswordInput, SegmentedControl, Select, Switch } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { useMediaQuery } from '@mantine/hooks';
import { Link as To } from '@tanstack/react-router';
import { type ReactNode, useState } from 'react';
import { api, forget, keepOffline, methods, refresh, useAction } from '../api';
import { type Look, useDevice, useLook } from '../device';
import { text, useFields } from '../form';
import { newPasswordProblem } from '../lib/check';
import { KEEP, plural, size } from '../lib/format';
import { dropMine, useWaiting } from '../queue';
import { Await, Heading, Page } from '../ui/parts';
import { useMay } from '../ui/role';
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

function ChangePassword({ email, close }: { email?: string; close: () => void }) {
  const { form, props } = useFields({
    initial: { current: '', password: '' },
    check: (v) => ({
      current: v.current ? '' : 'Enter the password you use now.',
      password: newPasswordProblem(v.password),
    }),
    save: async (v) => {
      await api.changePassword(v);
      close();
      tell('Changed your password');
    },
  });
  return (
    <form {...props} aria-label="Change password" className="flex max-w-[440px] flex-col gap-4 pb-5">
      {/* Tells password managers whose password this is. */}
      <input type="text" name="username" autoComplete="username" value={email ?? ''} readOnly hidden />
      <form.Field name="current">
        {(f) => <PasswordInput {...text(f)} label="Current password" autoComplete="current-password" autoFocus />}
      </form.Field>
      <form.Field name="password">
        {(f) => <PasswordInput {...text(f)} label="New password" autoComplete="new-password" />}
      </form.Field>
      <div className="flex gap-3">
        <form.Subscribe selector={(s) => s.isSubmitting}>
          {(busy) => (
            <Button type="submit" loading={busy}>
              Save password
            </Button>
          )}
        </form.Subscribe>
        <Button variant="default" onClick={close}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

/** What only the server's admin sees. */
function Server({ waiting }: { waiting: bigint }) {
  const server = useQuery(methods.getServer);
  const save = useAction(async (change: { allowSignUp: boolean }) => {
    await api.updateServer(change);
    await refresh(methods.getServer, methods.getSite);
    tell('Saved');
  });
  return (
    <Section title="This server">
      <Await query={server}>
        {(s) => (
          <>
            <Row
              name="Anyone can make an account"
              about={
                s.signUpIsFixed
                  ? 'Set by ALLOW_SIGN_UP on the server.'
                  : 'They have only their own links. Accounts made before keep working when this is off.'
              }
            >
              <Switch
                aria-label="Anyone can make an account"
                checked={s.allowSignUp}
                disabled={s.signUpIsFixed || save.isPending}
                onChange={(e) => save.mutate({ allowSignUp: e.currentTarget.checked })}
              />
            </Row>
            <Row name="Users" about="Who can use this server, and what each may do.">
              <Button component={To} to="/app/users" variant="default">
                Manage users
              </Button>
            </Row>
            <Row
              name="Safety"
              about={waiting > 0n ? `${plural(waiting, 'reported link')} to look at.` : 'Reported links, and the sites links may lead to.'}
            >
              <Button component={To} to="/app/safety" variant="default">
                {waiting > 0n ? 'Review reports' : 'Open safety'}
              </Button>
            </Row>
            <Row name="Metrics" about="The processor, memory and disk this server uses, as they change.">
              <Button component={To} to="/app/metrics" variant="default">
                Open metrics
              </Button>
            </Row>
            <Row name="Database" about={<span className="code">{s.folder}</span>}>
              {s.freeBytes > 0n && <span className="text-mut">{size(s.freeBytes)} free</span>}
            </Row>
          </>
        )}
      </Await>
    </Section>
  );
}

export function Settings() {
  const [changing, setChanging] = useState(false);
  const may = useMay();
  const [look] = useLook();
  const { offline, installer, set } = useDevice();
  const installed = useMediaQuery('(display-mode: standalone)', false, { getInitialValueInEffect: false });
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const account = useQuery(methods.getAccount);
  const waiting = useWaiting().length;

  const keep = useAction(async (days: string) => {
    await api.updateSettings({ retentionDays: Number(days) });
    await refresh(methods.getAccount);
    tell(`Keeping clicks for ${KEEP.find((p) => p.value === days)?.label}`);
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
        <Row
          name="Work offline"
          about={`Keeps your list on this device.${may.edit ? ' Links you add offline are created when you reconnect.' : ''}`}
        >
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
      {may.edit && (
        <Section title="Links">
          {may.connect && (
            <Row name="Domains" about={`Short links start with ${site.data?.host ?? 'this server’s domain'}, or with a domain of your own.`}>
              <Button component={To} to="/app/domains" variant="default">
                Manage domains
              </Button>
            </Row>
          )}
          <Row
            name="Keep click history for"
            about={
              <>
                {may.shares && 'For the links you create. '}
                Clicks are deleted at this age. A change counts for clicks from then on, and each link’s total stays.
              </>
            }
          >
            <Await query={account}>
              {(a) => (
                <Select
                  aria-label="Keep click history for"
                  w={150}
                  data={KEEP}
                  disabled={keep.isPending}
                  value={String(a.retentionDays)}
                  onChange={(v) => v && v !== String(a.retentionDays) && keep.mutate(v)}
                />
              )}
            </Await>
          </Row>
        </Section>
      )}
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
        <Row
          name="Password"
          about="Changing it signs you out on every other device. API keys keep working, so turn off any you don’t recognise."
        >
          {!changing && (
            <Button variant="default" onClick={() => setChanging(true)}>
              Change password
            </Button>
          )}
        </Row>
        {changing && <ChangePassword email={account.data?.email} close={() => setChanging(false)} />}
      </Section>
      {account.data && may.administer && <Server waiting={account.data.waitingReports} />}
    </Page>
  );
}
