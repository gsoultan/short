import { ActionIcon, AppShell, Tooltip } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { useNetwork } from '@mantine/hooks';
import { Link, Outlet } from '@tanstack/react-router';
import { methods } from '../api';
import { useDevice, useLook } from '../device';
import { Icon } from './icons';
import { Logo } from './parts';
import { groupsFor, isAt, isLinks, type Place, SETTINGS } from './places';
import { Profile } from './Profile';
import { useMay } from './role';
import { Search } from './Search';

const LookButton = () => {
  const [look, flip] = useLook();
  return (
    <ActionIcon onClick={flip} aria-label="Switch between light and dark" className="text-mut">
      <Icon name={look === 'dark' ? 'sun' : 'moon'} />
    </ActionIcon>
  );
};

/** What every line of the side menu looks like, wide or narrow. */
const line =
  'relative flex min-h-10 w-full items-center gap-3 rounded-[10px] px-3 text-[15px] font-medium text-mut transition-colors hover:bg-soft hover:text-ink';

function Item({ place: p, path, narrow, reported = 0 }: { place: Place; path: string; narrow: boolean; reported?: number }) {
  return (
    <Tooltip label={p.name} position="right" disabled={!narrow}>
      <Link
        to={p.to}
        activeOptions={{ exact: true }}
        aria-current={isAt(path, p.to) ? 'page' : undefined}
        className={`${line} aria-[current=page]:bg-tint aria-[current=page]:font-semibold aria-[current=page]:text-tintink`}
      >
        <Icon name={p.icon} />
        <span className={narrow ? 'sr-only' : 'truncate'}>{p.name}</span>
        {reported > 0 && (
          <span
            className={
              narrow
                ? 'absolute top-1.5 right-1.5 size-2.5 rounded-full bg-bad'
                : 'ml-auto rounded-full bg-badbg px-2 text-[13px] font-semibold text-bad'
            }
          >
            <span className={narrow ? 'sr-only' : undefined}>{reported}</span>
            <span className="sr-only"> reported</span>
          </span>
        )}
      </Link>
    </Tooltip>
  );
}

/** What is around every page of the app: a header, and a menu at the side or below on phones. */
export function Shell({ path }: { path: string }) {
  const { online } = useNetwork();
  const { narrow, set } = useDevice();
  const account = useQuery(methods.getAccount).data;
  const reported = Number(account?.waitingReports ?? 0);
  const may = useMay();
  const groups = groupsFor(may);
  // There is no room for the server's pages here; the profile menu has them.
  const tabs = [...groups.flatMap((g) => g.places).filter((p) => p.may !== 'administer'), SETTINGS];
  return (
    <AppShell
      layout="alt"
      header={{ height: { base: 60, sm: 64 } }}
      footer={{ height: { base: 'calc(60px + env(safe-area-inset-bottom))', sm: 0 } }}
      navbar={{ width: narrow ? 69 : 241, breakpoint: 'sm', collapsed: { mobile: true } }}
      styles={{ main: { background: 'var(--bg)' } }}
    >
      <AppShell.Header className="flex items-center gap-1 border-line! pr-3 pl-4 sm:pr-5 sm:pl-8">
        <div className="mr-auto sm:hidden">
          <Logo to="/app" />
        </div>
        <div className="sm:mr-auto">
          <Search />
        </div>
        <LookButton />
        <Profile account={account} waiting={reported} />
      </AppShell.Header>
      <AppShell.Navbar visibleFrom="sm" className="overflow-x-hidden border-line!">
        <div className="flex h-16 flex-none items-center px-5">
          <Logo to="/app" narrow={narrow} />
        </div>
        <nav aria-label="Main" className="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto px-3 py-2">
          {groups.map((g) => (
            <div key={g.name ?? ''} role={g.name && 'group'} aria-label={g.name} className="flex flex-col gap-1">
              {g.name &&
                (narrow ? (
                  <div className="mx-2 my-2 border-t border-line" />
                ) : (
                  <div aria-hidden className="truncate px-3 pt-4 pb-1 text-[13px] font-medium text-mut">
                    {g.name}
                  </div>
                ))}
              {g.places.map((p) => (
                <Item key={p.to} place={p} path={path} narrow={narrow} reported={p.to === '/app/safety' ? reported : 0} />
              ))}
            </div>
          ))}
          <div className="mt-auto pt-4">
            <Item place={SETTINGS} path={path} narrow={narrow} />
          </div>
        </nav>
        <div className="flex-none border-t border-line px-3 py-2">
          <Tooltip label="Expand" position="right" disabled={!narrow}>
            <button type="button" className={line} onClick={() => set({ narrow: !narrow })}>
              <Icon name="sidebar" />
              <span className={narrow ? 'sr-only' : undefined}>{narrow ? 'Expand' : 'Collapse'}</span>
              <span className="sr-only"> menu</span>
            </button>
          </Tooltip>
        </div>
      </AppShell.Navbar>
      <AppShell.Main>
        {!online && (
          <div role="status" className="border-b border-line bg-soft">
            <p className="mx-auto flex max-w-[1184px] items-start gap-3 px-4 py-3 sm:px-8">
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
          {tabs.map((p) => (
            <Link
              key={p.to}
              to={p.to}
              activeOptions={{ exact: true }}
              aria-current={isAt(path, p.to) ? 'page' : undefined}
              className="flex min-h-[60px] flex-1 flex-col items-center justify-center gap-0.5 text-[13px] font-medium text-mut aria-[current=page]:font-semibold aria-[current=page]:text-pri"
            >
              <Icon name={p.icon} size={22} />
              {p.name}
            </Link>
          ))}
        </nav>
      </AppShell.Footer>
    </AppShell>
  );
}
