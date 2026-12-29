import { Menu, UnstyledButton } from '@mantine/core';
import { Link as To } from '@tanstack/react-router';
import type { Account } from '../gen/short_pb';
import { plural } from '../lib/format';
import { useLeave, useWaiting } from '../queue';
import { Icon } from './icons';
import { ABOUT, groupsFor, SETTINGS } from './places';
import { roleName, useMay } from './role';

/** Who is signed in, and what belongs to them. */
export function Profile({ account, waiting }: { account?: Account; waiting: number }) {
  const leave = useLeave();
  const server = groupsFor(useMay()).flatMap((g) => g.places).filter((p) => p.may === 'administer');
  const unsent = useWaiting().length;
  const initial = account?.email[0]?.toUpperCase();
  return (
    <Menu>
      <Menu.Target>
        <UnstyledButton className="ml-1 flex! h-10 items-center gap-1 rounded-full! pr-0 text-mut! sm:pr-1.5 sm:hover:bg-soft">
          <span className="relative">
            <Face initial={initial} />
            <span className="sr-only">Your account</span>
            {waiting > 0 && (
              <span className="absolute top-0 right-0 size-2.5 rounded-full border-2 border-panel bg-bad box-content sm:hidden">
                <span className="sr-only">, {waiting} reported</span>
              </span>
            )}
          </span>
          <span className="hidden sm:block">
            <Icon name="down" size={16} />
          </span>
        </UnstyledButton>
      </Menu.Target>
      <Menu.Dropdown>
        <div className="flex items-center gap-3 px-2.5 py-2">
          <Face initial={initial} />
          <div className="min-w-0">
            <div className="truncate font-semibold" title={account?.email}>
              {account?.email}
            </div>
            <div className="text-sm text-mut">{roleName(account?.role ?? '')}</div>
          </div>
        </div>
        <Menu.Divider />
        {/* The tabs of a phone have no room for these. */}
        {server.map((p) => (
          <Menu.Item key={p.to} component={To} to={p.to} hiddenFrom="sm" leftSection={<Icon name={p.icon} size={18} />}>
            {p.name}
            {p.to === '/app/safety' && waiting > 0 && ` (${waiting} reported)`}
          </Menu.Item>
        ))}
        {[SETTINGS, ABOUT].map((p) => (
          <Menu.Item key={p.to} component={To} to={p.to} leftSection={<Icon name={p.icon} size={18} />}>
            {p.name}
          </Menu.Item>
        ))}
        <Menu.Item
          closeMenuOnClick={false}
          disabled={leave.isPending}
          leftSection={<Icon name="leave" size={18} />}
          onClick={() => leave.mutate()}
        >
          Sign out
          {unsent > 0 && <span className="block text-sm text-bad">{plural(unsent, 'waiting link')} will be lost</span>}
        </Menu.Item>
      </Menu.Dropdown>
    </Menu>
  );
}

const Face = ({ initial }: { initial?: string }) => (
  <span aria-hidden className="grid size-9 flex-none place-items-center rounded-full bg-tint text-[15px] font-semibold text-tintink">
    {initial}
  </span>
);
