import { Button, TextInput } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { useState } from 'react';
import { api, methods, refresh, useAction } from '../api';
import { text, useFields } from '../form';
import type { Delivery, Webhook } from '../gen/short_pb';
import { bare, count, relative, time } from '../lib/format';
import { Icon } from '../ui/icons';
import { Await, Heading, Page, Pill, Rows, Secret, type Tone } from '../ui/parts';
import { For } from '../ui/role';
import { tell } from '../ui/tell';

const reload = () => refresh(methods.listWebhooks, methods.listDeliveries);

export const Webhooks = () => (
  <For may="connect">
    <WebhooksPage />
  </For>
);

function WebhooksPage() {
  const [secret, setSecret] = useState<{ value: string; of: bigint }>();
  const hooks = useQuery(methods.listWebhooks, {}, { refetchInterval: 30_000 });
  const sent = useQuery(methods.listDeliveries, {}, {
    // One that is due now is being sent.
    refetchInterval: (q) => (q.state.data?.deliveries.some(isDue) ? 1000 : 30_000),
  });
  const { form, props } = useFields({
    initial: { url: '' },
    check: (v) => ({ url: v.url.trim() ? '' : 'Enter the address of your server.' }),
    save: async (v, reset) => {
      const made = await api.createWebhook({ url: v.url });
      setSecret({ value: made.secret, of: made.webhook?.id ?? 0n });
      reset();
      await reload();
    },
  });
  return (
    <Page>
      <Heading title="Webhooks">
        Your server gets a message when one of your links reaches 100, 1,000, 10,000 or 100,000 clicks.
      </Heading>
      <form {...props} className="max-w-[640px]" aria-label="Add a webhook">
        <form.Field name="url">
          {(f) => (
            <TextInput
              {...text(f)}
              label="Send messages to"
              type="url"
              placeholder="https://api.example.com/clicks"
              autoComplete="off"
              inputContainer={(input) => (
                <div className="flex flex-wrap gap-2.5">
                  <div className="min-w-0 flex-[999_1_240px]">{input}</div>
                  <form.Subscribe selector={(s) => s.isSubmitting}>
                    {(busy) => (
                      <Button type="submit" h={48} className="flex-auto" loading={busy}>
                        Add webhook
                      </Button>
                    )}
                  </form.Subscribe>
                </div>
              )}
            />
          )}
        </form.Field>
      </form>
      {secret && (
        <Secret value={secret.value} name="signing secret" onHide={() => setSecret(undefined)}>
          <strong>Copy this signing secret now.</strong> Your server uses it to check that a message came from here.
        </Secret>
      )}
      <Await query={hooks}>
        {({ webhooks }) =>
          webhooks.length > 0 && (
            <Rows label="Webhooks">
              {webhooks.map((h) => (
                <Hook key={String(h.id)} hook={h} onOff={() => secret?.of === h.id && setSecret(undefined)} />
              ))}
            </Rows>
          )
        }
      </Await>
      <section className="flex flex-col gap-3 pt-3">
        <h2 className="font-head text-xl font-bold">Sent messages</h2>
        <Await query={sent}>
          {({ deliveries }) =>
            deliveries.length ? (
              <Rows label="Sent messages">
                {deliveries.map((d) => (
                  <Sent key={String(d.id)} message={d} />
                ))}
              </Rows>
            ) : (
              <p className="text-mut">Nothing was sent yet. A test shows up here too.</p>
            )
          }
        </Await>
      </section>
    </Page>
  );
}

function Hook({ hook, onOff }: { hook: Webhook; onOff: () => void }) {
  const name = bare(hook.url);
  const test = useAction(async () => {
    await api.testWebhook({ webhookId: hook.id });
    tell('Sending a test. It shows up below.');
    await reload();
  });
  const off = useAction(async () => {
    await api.deleteWebhook({ id: hook.id });
    onOff();
    tell(`Turned off ${name}`, () => on.mutate());
    await reload();
  });
  const on = useAction(async () => {
    await api.restoreWebhook({ id: hook.id });
    await reload();
  });
  return (
    <li className="flex flex-wrap items-center gap-x-4 gap-y-2 py-3.5">
      <div className="flex min-w-0 flex-[1_1_300px] flex-wrap items-center gap-x-3.5 gap-y-1.5">
        <span className="code">{name}</span>
        <Pill tone={hook.failing ? 'bad' : 'good'}>{hook.failing ? 'Not answering' : 'Working'}</Pill>
      </div>
      <div className="flex gap-2.5">
        <Button variant="default" loading={test.isPending} onClick={() => test.mutate()}>
          Send a test
        </Button>
        <Button variant="default" c="var(--bad)" loading={off.isPending} onClick={() => off.mutate()}>
          Turn off
        </Button>
      </div>
    </li>
  );
}

const isDue = (d: Delivery) => d.status === 'waiting' && Number(d.nextAt) <= Date.now() / 1000 + 1;

function state(d: Delivery): [string, Tone, string] {
  if (d.status === 'delivered') return ['Delivered', 'good', ''];
  if (d.status === 'failed') return ['Not delivered', 'bad', d.error];
  if (isDue(d)) return [d.attempts ? 'Trying again' : 'Sending', 'warn', d.error];
  return ['Trying again', 'warn', `${d.error} Next try ${relative(d.nextAt)}.`];
}

function Sent({ message: d }: { message: Delivery }) {
  const [label, tone, why] = state(d);
  const again = useAction(async () => {
    await api.retryDelivery({ id: d.id });
    tell('Sending it again');
    await reload();
  });
  return (
    <li className="flex min-h-[73px] flex-wrap items-center gap-x-5 gap-y-1 py-3.5">
      <div className="min-w-0 flex-[3_1_250px]">
        <div className="font-semibold [overflow-wrap:anywhere]">
          {d.link ? `${d.link} reached ${count(d.clicks)} clicks` : 'Test message'}
        </div>
        <div className="code text-sm text-mut">{bare(d.url)}</div>
      </div>
      <span className="flex-[0_1_150px] text-[15px] text-mut">{time(d.createdAt)}</span>
      <div className="flex flex-[2_1_240px] flex-wrap items-center gap-x-3 gap-y-1.5">
        <Pill tone={tone}>{label}</Pill>
        <span className="text-[15px] text-mut">{why}</span>
      </div>
      <div className="flex flex-[0_0_140px] justify-end">
        {d.status === 'failed' && (
          <Button variant="default" px={12} leftSection={<Icon name="again" />} loading={again.isPending} onClick={() => again.mutate()}>
            Send again
          </Button>
        )}
      </div>
    </li>
  );
}
