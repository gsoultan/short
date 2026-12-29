import { useQuery } from '@connectrpc/connect-query';
import type { ReactNode } from 'react';
import { methods } from '../api';
import { Page, Trouble } from './parts';

/** What an account may do, in the order of the server's list. */
export const ROLES = [
  { value: 'administrator', label: 'Administrator', about: 'Everything, with users, settings and safety' },
  { value: 'operator', label: 'Operator', about: 'Creates, changes and deletes the team’s links' },
  { value: 'viewer', label: 'Viewer', about: 'Sees the team’s links and clicks, changes nothing' },
  { value: 'member', label: 'Member', about: 'Has only their own links, which the team doesn’t see' },
];

export const roleName = (role: string) => ROLES.find((r) => r.value === role)?.label ?? role;

/** What the signed-in account may do. The server checks it again. */
export function useMay() {
  // Saved by an older version, it has no role yet.
  const role = useQuery(methods.getAccount).data?.role;
  return {
    /** Create, change and delete links. */
    edit: role !== 'viewer',
    /** Change domains and webhooks. */
    connect: role !== 'viewer' && role !== 'operator',
    administer: role === 'administrator',
    /** Whether others see their links too. */
    shares: !!role && role !== 'member',
  };
}

/** A page for those who may do something, opened by its address. */
export const For = ({ may, children }: { may: 'edit' | 'connect' | 'administer'; children: ReactNode }) =>
  useMay()[may] ? (
    children
  ) : (
    <Page>
      <Trouble message="Your role doesn’t include this page. An administrator can change it." />
    </Page>
  );
