import { ActionIcon, AppShell } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { useNetwork } from '@mantine/hooks';
import { Link, Outlet } from '@tanstack/react-router';
import { methods } from '../api';
import { useLook } from '../device';
import { Icon, type IconName } from './icons';
import { Logo } from './parts';
import { useMay } from './role';
import { UpdateBadge } from './UpdateBadge';

const NAV: { to: string; name: string; icon: IconName }[] = [
  { to: '/app', name: 'Links', icon: 'links' },
  { to: '/app/domains', name: 'Domains', icon: 'domains' },
  { to: '/app/webhooks', name: 'Webhooks', icon: 'webhooks' },
  { to: '/app/api-keys', name: 'API keys', icon: 'key' },
  { to: '/app/settings', name: 'Settings', icon: 'settings' },
];

/** Only for who may change them. */
const CONNECT = ['/app/domains', '/app/webhooks'];

const SAFETY = '/app/safety';
/** Only for administrators. On phones, where there is no room, Settings has them. */
const ADMIN: typeof NAV = [
  { to: '/app/users', name: 'Users', icon: 'users' },
  { to: SAFETY, name: 'Safety', icon: 'shield' },
  { to: '/app/metrics', name: 'Metrics', icon: 'chart' },
];

// A link's clicks, its rules and the import page belong to Links.
const isLinks = (path: string) => /^\/app(\/?$|\/links|\/import)/.test(path);

const LookButton = () => {
  const [, flip] = useLook();
  return (
    <ActionIcon onClick={flip} aria-label="Switch between light and dark">
      <Icon name="moon" />
    </ActionIcon>
  );
};

/** The menu around every page of the app: at the side, or below on phones. */
export function Shell({ path }: { path: string }) {
  const { online } = useNetwork();
  const account = useQuery(methods.getAccount).data;
  const waiting = Number(account?.waitingReports ?? 0);
  const may = useMay();
  const nav = NAV.filter((n) => may.connect || !CONNECT.includes(n.to));
  const current = (to: string) => (to === '/app' ? isLinks(path) : path.startsWith(to));
  return (
    <AppShell
      layout="alt"
      header={{ height: { base: 60, sm: 0 } }}
      footer={{ height: { base: 'calc(60px + env(safe-area-inset-bottom))', sm: 0 } }}
      navbar={{ width: 221, breakpoint: 'sm', collapsed: { mobile: true } }}
      styles={{ main: { background: 'var(--bg)' } }}
    >
      <AppShell.Header hiddenFrom="sm" className="flex items-center justify-between border-line! pr-3 pl-5">
        <Logo to="/app" />
        <LookButton />
      </AppShell.Header>
      <AppShell.Navbar visibleFrom="sm" className="gap-5 border-line! px-4 py-5">
        <div className="px-2">
          <Logo to="/app" />
        </div>
        <nav aria-label="Main" className="flex flex-1 flex-col gap-1">
          {[...nav, ...(may.administer ? ADMIN : [])].map((n) => (
            <Link
              key={n.to}
              to={n.to}
              activeOptions={{ exact: true }}
              aria-current={current(n.to) ? 'page' : undefined}
              className="flex min-h-11 items-center gap-2.5 rounded-lg px-3 text-[15px] font-medium text-mut hover:bg-soft aria-[current=page]:bg-tint aria-[current=page]:font-semibold aria-[current=page]:text-tintink"
            >
              <Icon name={n.icon} size={18} />
              {n.name}
              {n.to === '/app/settings' && account?.isAdmin && <UpdateBadge />}
              {n.to === SAFETY && waiting > 0 && (
                <span className="ml-auto rounded-full bg-badbg px-2 text-[13px] font-semibold text-bad" aria-label={`${waiting} reported`}>
                  {waiting}
                </span>
              )}
            </Link>
          ))}
        </nav>
        <LookButton />
      </AppShell.Navbar>
      <AppShell.Main>
        {!online && (
          <div role="status" className="border-b border-line">
            <p className="mx-auto flex max-w-[1120px] items-start gap-3 px-5 py-3 sm:px-8">
              <span className="pt-0.5">
                <Icon name="offline" />
              </span>
              <span>
                <strong>You’re offline.</strong>{' '}
                {isLinks(path) && path.length < 6
                  ? `This is the list from your last visit.${may.edit ? ' Links you add now are created when you reconnect.' : ''}`
                  : 'This is what your last visit showed. Changes need a connection.'}
              </span>
            </p>
          </div>
        )}
        <Outlet />
      </AppShell.Main>
      <AppShell.Footer hiddenFrom="sm" className="border-line! pb-[env(safe-area-inset-bottom)]">
        <nav aria-label="Main" className="flex">
          {nav.map((n) => (
            <Link
              key={n.to}
              to={n.to}
              activeOptions={{ exact: true }}
              aria-current={current(n.to) || (n.to === '/app/settings' && ADMIN.some((a) => current(a.to))) ? 'page' : undefined}
              className="flex min-h-[60px] flex-1 flex-col items-center justify-center gap-0.5 text-[13px] font-medium text-mut aria-[current=page]:font-semibold aria-[current=page]:text-pri"
            >
              <Icon name={n.icon} size={22} />
              {n.name}
            </Link>
          ))}
        </nav>
      </AppShell.Footer>
    </AppShell>
  );
}
