import { Button, TextInput } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { useState } from 'react';
import { api, methods, refresh, useAction } from '../api';
import { text, useFields } from '../form';
import type { ApiKey } from '../gen/short_pb';
import { day } from '../lib/format';
import { Await, Heading, Page, Rows, Secret } from '../ui/parts';
import { tell } from '../ui/tell';

const reload = () => refresh(methods.listApiKeys);

export function ApiKeys() {
  const [fresh, setFresh] = useState<{ value: string; of: bigint }>();
  const keys = useQuery(methods.listApiKeys);
  const { form, props } = useFields({
    initial: { name: '' },
    check: (v) => ({ name: v.name.trim() ? '' : 'Name the program, so you recognise the key later.' }),
    save: async (v, reset) => {
      const made = await api.createApiKey({ name: v.name.trim() });
      setFresh({ value: made.secret, of: made.key?.id ?? 0n });
      reset();
      await reload();
    },
  });
  return (
    <Page>
      <Heading title="API keys">
        A key lets another program create links and read clicks as you. Give each program its own, so you can turn one off without
        breaking the rest. The{' '}
        <a href="/api/openapi.json" className="font-semibold text-ink underline">
          API description
        </a>{' '}
        lists every call.
      </Heading>
      <form {...props} className="max-w-[640px]" aria-label="Create a key">
        <form.Field name="name">
          {(f) => (
            <TextInput
              {...text(f)}
              label="What will use this key?"
              placeholder="Newsletter script"
              autoComplete="off"
              inputContainer={(input) => (
                <div className="flex flex-wrap gap-2.5">
                  <div className="min-w-0 flex-[999_1_240px]">{input}</div>
                  <form.Subscribe selector={(s) => s.isSubmitting}>
                    {(busy) => (
                      <Button type="submit" h={48} className="flex-auto" loading={busy}>
                        Create key
                      </Button>
                    )}
                  </form.Subscribe>
                </div>
              )}
            />
          )}
        </form.Field>
      </form>
      {fresh && (
        <Secret value={fresh.value} name="key" onHide={() => setFresh(undefined)}>
          <strong>Copy this key now.</strong> It isn’t stored, so it can’t be shown again.
        </Secret>
      )}
      <Await query={keys}>
        {({ keys: list }) =>
          list.length ? (
            <Rows label="API keys">
              {list.map((k) => (
                <Key key={String(k.id)} of={k} onOff={() => fresh?.of === k.id && setFresh(undefined)} />
              ))}
            </Rows>
          ) : (
            <p className="text-mut">No program has a key yet.</p>
          )
        }
      </Await>
    </Page>
  );
}

function Key({ of, onOff }: { of: ApiKey; onOff: () => void }) {
  const off = useAction(async () => {
    await api.revokeApiKey({ id: of.id });
    onOff();
    tell(`Turned off ${of.name}`, () => on.mutate());
    await reload();
  });
  const on = useAction(async () => {
    await api.restoreApiKey({ id: of.id });
    await reload();
  });
  return (
    <li className="flex flex-wrap items-center gap-x-8 gap-y-1 py-3.5">
      <strong className="flex-[2_1_200px] [overflow-wrap:anywhere]">{of.name}</strong>
      <span className="code flex-[1_1_130px] text-[15px] text-mut">{of.prefix}…</span>
      <span className="flex-[1_1_170px] text-mut">{of.lastUsedAt ? `Last used ${day(of.lastUsedAt)}` : 'Not used yet'}</span>
      <Button variant="default" c="var(--bad)" aria-label={`Turn off ${of.name}`} loading={off.isPending} onClick={() => off.mutate()}>
        Turn off
      </Button>
    </li>
  );
}
