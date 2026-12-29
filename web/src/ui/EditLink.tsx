import { Button, Checkbox, Drawer, Group, PasswordInput, Textarea, TextInput } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { Link as To } from '@tanstack/react-router';
import { useRef } from 'react';
import { api, methods, refreshLinks, useAction } from '../api';
import { text, useFields } from '../form';
import type { Link } from '../gen/short_pb';
import { urlProblem } from '../lib/check';
import { endOf, lastDay, today } from '../lib/format';
import { Icon } from './icons';
import { Await, Name } from './parts';
import { tell } from './tell';

interface Props {
  /** The link to change; nothing is shown without one. */
  id?: string;
  /** The link as the list has it. */
  known?: Link;
  onClose: () => void;
  onDeleted: (link: Link) => void;
}

export function EditLink({ id, known, onClose, onDeleted }: Props) {
  // Kept while the drawer slides away.
  const last = useRef(id);
  last.current = id ?? last.current;
  const link = useQuery(
    methods.getLink,
    { id: BigInt(last.current ?? 0) },
    { enabled: !!id && !known, initialData: known, staleTime: Number.POSITIVE_INFINITY },
  );
  return (
    <Drawer opened={!!id} onClose={onClose} title="Edit link" closeButtonProps={{ 'aria-label': 'Close', size: 44 }}>
      <Await query={{ ...link, data: known ?? link.data }}>
        {(l) => <Fields key={String(l.id)} link={l} onClose={onClose} onDeleted={onDeleted} />}
      </Await>
    </Drawer>
  );
}

function Fields({ link, onClose, onDeleted }: { link: Link } & Pick<Props, 'onClose' | 'onDeleted'>) {
  const name = `${link.host}/${link.code}`;
  const day = lastDay(link.expiresAt);
  const { form, props } = useFields({
    initial: { url: link.url, day, locked: link.hasPassword, password: '' },
    check: (v) => ({
      url: urlProblem(v.url, 'Enter the address this link goes to.'),
      day: !v.day || v.day === day || endOf(v.day) * 1000 > Date.now() ? '' : 'Choose an end date in the future.',
      password: v.locked && !link.hasPassword && !v.password ? 'Choose a password.' : '',
    }),
    rename: (f) => (f === 'expires_at' ? 'day' : f),
    save: async (v) => {
      await api.updateLink({
        id: link.id,
        url: v.url.trim() === link.url ? undefined : v.url.trim(),
        expiresAt: v.day === day ? undefined : BigInt(v.day ? endOf(v.day) : 0),
        password: v.locked ? v.password || undefined : link.hasPassword ? '' : undefined,
      });
      onClose();
      tell(`Saved ${name}`);
      await refreshLinks();
    },
  });
  const remove = useAction(async () => {
    await api.deleteLink({ id: link.id });
    onClose();
    onDeleted(link);
    tell(`Deleted ${name}`, () => restore.mutate());
    await refreshLinks();
  });
  const restore = useAction(async () => {
    await api.restoreLink({ id: link.id });
    await refreshLinks();
  });

  return (
    <form {...props} className="flex flex-col gap-5">
      <span className="text-lg">
        <Name of={link} />
      </span>
      <form.Field name="url">
        {(f) => (
          <Textarea
            {...text(f)}
            label="Goes to"
            rows={4}
            data-autofocus
            description="People who already have the short link go to the new address."
            inputWrapperOrder={['label', 'input', 'error', 'description']}
          />
        )}
      </form.Field>
      <Button
        component={To}
        to="/app/links/$id/routes"
        params={{ id: String(link.id) } as never}
        variant="default"
        className="self-start"
        leftSection={<Icon name="routes" size={18} />}
      >
        {link.targets.length ? 'See its country, device and split rules' : 'Send people to different addresses'}
      </Button>
      <form.Field name="day">
        {(f) => <TextInput {...text(f)} label="Stops working after" type="date" min={link.status === 'expired' ? undefined : today()} />}
      </form.Field>
      <form.Field name="locked">
        {(f) => (
          <Checkbox
            size="md"
            label="Ask for a password"
            styles={{ label: { fontWeight: 600, fontSize: 16 } }}
            checked={f.state.value}
            onChange={(e) => f.handleChange(e.currentTarget.checked)}
          />
        )}
      </form.Field>
      <form.Subscribe selector={(s) => s.values.locked}>
        {(on) =>
          on && (
            <form.Field name="password">
              {(f) => (
                <PasswordInput
                  {...text(f)}
                  label={link.hasPassword ? 'New password' : 'Password'}
                  autoComplete="new-password"
                  placeholder={link.hasPassword ? 'Leave empty to keep the current one' : undefined}
                />
              )}
            </form.Field>
          )
        }
      </form.Subscribe>
      <Group gap={10}>
        <form.Subscribe selector={(s) => s.isSubmitting}>
          {(busy) => (
            <Button type="submit" flex={1} loading={busy}>
              Save changes
            </Button>
          )}
        </form.Subscribe>
        <Button variant="default" onClick={onClose}>
          Cancel
        </Button>
      </Group>
      <div className="mt-2 border-t border-line pt-4">
        <Button variant="subtle" c="var(--bad)" px={12} leftSection={<Icon name="trash" />} loading={remove.isPending} onClick={() => remove.mutate()}>
          Delete link
        </Button>
      </div>
    </form>
  );
}
