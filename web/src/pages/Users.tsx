import { Button, Card, Select, type SelectProps, TextInput } from '@mantine/core';
import { useInfiniteQuery, useQuery } from '@connectrpc/connect-query';
import { useDebouncedValue } from '@mantine/hooks';
import { keepPreviousData } from '@tanstack/react-query';
import { useState } from 'react';
import { api, methods, refresh, refreshLinks, useAction } from '../api';
import { text, useFields } from '../form';
import type { UserInfo } from '../gen/short_pb';
import { emailProblem } from '../lib/check';
import { day, plural } from '../lib/format';
import { Icon } from '../ui/icons';
import { Await, Heading, Page, Pill, Rows, Secret } from '../ui/parts';
import { For, ROLES, roleName } from '../ui/role';
import { tell } from '../ui/tell';

// The links that are seen change with the team.
const reload = () => Promise.all([refresh(methods.listUsers, methods.getSafety), refreshLinks()]);

/** A choice of roles that says what each may do. */
const RoleSelect = (props: SelectProps) => (
  <Select
    {...props}
    data={ROLES}
    maxDropdownHeight={360}
    comboboxProps={{ width: 320, position: 'bottom-start', shadow: 'md' }}
    renderOption={({ option }) => (
      <span>
        <span className="block font-semibold">{option.label}</span>
        <span className="block text-sm text-mut">{ROLES.find((r) => r.value === option.value)?.about}</span>
      </span>
    )}
  />
);

/** Who may use this server. Only for administrators. */
export const Users = () => (
  <For may="administer">
    <Page>
      <Heading title="Users">
        Administrators, operators and viewers are a team: they see the same links and clicks. A member has only their own.
      </Heading>
      <Add />
      <List />
    </Page>
  </For>
);

function Add() {
  const [fresh, setFresh] = useState<{ email: string; password: string }>();
  const { form, props } = useFields({
    initial: { email: '', role: 'viewer' },
    check: (v) => ({ email: emailProblem(v.email) }),
    save: async (v, reset) => {
      const made = await api.addUser({ email: v.email.trim(), role: v.role });
      setFresh({ email: made.user?.email ?? v.email, password: made.password });
      reset();
      await reload();
    },
  });
  return (
    <>
      <Card component="form" {...props} className="flex-row! flex-wrap items-start gap-x-3 gap-y-4" aria-label="Add a user">
        <form.Field name="email">
          {(f) => (
            <TextInput
              {...text(f)}
              type="email"
              label="Email"
              placeholder="ann@example.com"
              autoComplete="off"
              className="min-w-0 flex-[999_1_260px]"
            />
          )}
        </form.Field>
        <form.Field name="role">
          {(f) => (
            <RoleSelect
              label="Role"
              className="flex-[1_1_260px]"
              value={f.state.value}
              onChange={(v) => v && f.handleChange(v)}
              description={ROLES.find((r) => r.value === f.state.value)?.about}
              inputWrapperOrder={['label', 'input', 'description', 'error']}
            />
          )}
        </form.Field>
        <form.Subscribe selector={(s) => s.isSubmitting}>
          {(busy) => (
            <Button type="submit" h={44} className="flex-auto sm:mt-[29px]" loading={busy}>
              Add user
            </Button>
          )}
        </form.Subscribe>
      </Card>
      {fresh && <Password {...fresh} onHide={() => setFresh(undefined)} />}
    </>
  );
}

const Password = ({ email, password, onHide }: { email: string; password: string; onHide: () => void }) => (
  <Secret value={password} name="password" onHide={onHide}>
    <strong>Send this password to {email} now.</strong> It can’t be shown again. They sign in with it at {location.host}, and can
    change it under Settings.
  </Secret>
);

function List() {
  const [typed, setTyped] = useState('');
  const [query] = useDebouncedValue(typed.trim(), 250);
  const users = useInfiniteQuery(
    methods.listUsers,
    { query, limit: 50, cursor: '' },
    {
      pageParamKey: 'cursor',
      getNextPageParam: (p) => p.next || undefined,
      placeholderData: keepPreviousData,
      meta: { passing: !!query },
    },
  );
  const me = useQuery(methods.getAccount).data?.email;
  const list = users.data?.pages.flatMap((p) => p.users) ?? [];
  return (
    <Await query={users}>
      {() => (
        <div className="mt-3 flex flex-col gap-4">
          <TextInput
            type="search"
            aria-label="Search users"
            placeholder="Search by email"
            className="max-w-[420px]"
            leftSection={<Icon name="search" />}
            leftSectionWidth={44}
            value={typed}
            onChange={(e) => setTyped(e.currentTarget.value)}
          />
          {list.length ? (
            <Rows label="Users">
              {list.map((u) => (
                <One key={String(u.id)} user={u} mine={u.email === me} />
              ))}
            </Rows>
          ) : (
            <p className="text-mut">Nobody here has an email like that.</p>
          )}
          {users.hasNextPage && (
            <Button variant="default" className="self-center" loading={users.isFetchingNextPage} onClick={() => users.fetchNextPage()}>
              Show more users
            </Button>
          )}
        </div>
      )}
    </Await>
  );
}

const shares = (role: string) => role !== 'member';

/** What a new role changes about who sees their links. */
function moved(u: UserInfo, role: string) {
  const now = `${u.email} is now ${/^[ao]/.test(role) ? 'an' : 'a'} ${roleName(role).toLowerCase()}.`;
  if (shares(u.role) === shares(role)) return now;
  return `${now} ${shares(role) ? 'The team sees their links.' : 'The team no longer sees their links.'}`;
}

function One({ user: u, mine }: { user: UserInfo; mine: boolean }) {
  const [password, setPassword] = useState('');
  const { id, email } = u;
  const act = useAction(async ({ run, said, undo }: { run: () => Promise<unknown>; said: string; undo?: () => Promise<unknown> }) => {
    await run();
    tell(said, undo && (() => act.mutate({ run: undo, said: 'Undone' })));
    await reload();
  });
  const renew = useAction(async () => setPassword((await api.resetPassword({ id })).password));
  const busy = act.isPending || renew.isPending;
  const suspend = (on: boolean) => () => api.suspendAccount({ userId: id, suspend: on });
  return (
    <li className="flex flex-col gap-3 py-3.5">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <div className="min-w-0 flex-[1_1_240px]">
          <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1">
            <span className="font-semibold [overflow-wrap:anywhere]">{email}</span>
            {mine && <Pill tone="off">You</Pill>}
            {u.suspended && <Pill tone="bad">Suspended</Pill>}
          </div>
          <div className="text-[15px] text-mut">
            {u.links ? plural(u.links, 'link') : 'No links yet'}, here since {day(u.createdAt)}
          </div>
        </div>
        {mine || u.suspended ? (
          <span className="w-[170px] text-mut">{roleName(u.role)}</span>
        ) : (
          <RoleSelect
            aria-label={`Role of ${email}`}
            w={170}
            value={u.role}
            disabled={busy}
            onChange={(role) =>
              role &&
              role !== u.role &&
              act.mutate({
                run: () => api.updateUser({ id, role }),
                said: moved(u, role),
                undo: () => api.updateUser({ id, role: u.role }),
              })
            }
          />
        )}
        <div className="flex flex-wrap gap-2.5 sm:w-[270px] sm:justify-end">
          {!mine && !u.suspended && (
            <Button variant="default" disabled={busy} aria-label={`New password for ${email}`} onClick={() => renew.mutate()}>
              New password
            </Button>
          )}
          {u.suspended && (
            <Button
              variant="default"
              disabled={busy}
              aria-label={`Lift the suspension of ${email}`}
              onClick={() => act.mutate({ run: suspend(false), said: `${email} can use the server again` })}
            >
              Lift suspension
            </Button>
          )}
          {!mine && !u.suspended && u.role === 'member' && (
            <Button
              variant="default"
              c="var(--bad)"
              disabled={busy}
              aria-label={`Suspend ${email}`}
              onClick={() => act.mutate({ run: suspend(true), said: `Suspended ${email} and their links`, undo: suspend(false) })}
            >
              Suspend
            </Button>
          )}
          {!mine && !u.suspended && u.role !== 'member' && (
            <Button
              variant="default"
              c="var(--bad)"
              disabled={busy}
              aria-label={`Remove ${email}`}
              onClick={() =>
                act.mutate({
                  run: () => api.removeUser({ id }),
                  said: `Removed ${email}.${u.links ? ' Their links keep working.' : ''}`,
                  undo: () => api.restoreUser({ id }),
                })
              }
            >
              Remove
            </Button>
          )}
        </div>
      </div>
      {password && <Password email={email} password={password} onHide={() => setPassword('')} />}
    </li>
  );
}
