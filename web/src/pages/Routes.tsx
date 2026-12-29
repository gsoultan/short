import { ActionIcon, Button, Card, NumberInput, Select, TextInput } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { getRouteApi, Link as To, useNavigate } from '@tanstack/react-router';
import { useState } from 'react';
import { api, methods, refresh, refreshLinks } from '../api';
import { problem, text, useFields } from '../form';
import type { Link } from '../gen/short_pb';
import { COUNTRIES } from '../lib/countries';
import { bare } from '../lib/format';
import { fieldOf, outcome, type Plan, planOf, planProblems, shareOf, targetsOf } from '../lib/routes';
import { Icon } from '../ui/icons';
import { Await, Back, Page } from '../ui/parts';
import { For } from '../ui/role';
import { tell } from '../ui/tell';

const route = getRouteApi('/app/in/app/links/$id/routes');

const DEVICES = [
  { value: 'phone', label: 'Phone' },
  { value: 'computer', label: 'Computer' },
  { value: 'tablet', label: 'Tablet' },
];
// Mantine's Select has no empty value.
const ANY = 'any';
const FADES = [1, 0.55, 0.3, 0.18];

export const Routes = () => (
  <For may="edit">
    <RoutesPage />
  </For>
);

function RoutesPage() {
  const { id } = route.useParams();
  const link = useQuery(methods.getLink, { id: BigInt(id) });
  return (
    <Page>
      <Back to="/app/links/$id" params={{ id }} />
      <Await query={link}>{(l) => <Editor key={String(l.id)} link={l} />}</Await>
    </Page>
  );
}

function Editor({ link }: { link: Link }) {
  const navigate = useNavigate();
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const id = String(link.id);
  const { form, props } = useFields<Plan>({
    initial: planOf(link),
    check: planProblems,
    rename: fieldOf,
    save: async (plan) => {
      const [first] = plan.sides;
      await api.updateLink({
        id: link.id,
        url: first?.url.trim(),
        weight: Number(first?.weight) || 1,
        targets: { items: targetsOf(plan) },
      });
      await Promise.all([refreshLinks(), refresh(methods.getStats)]);
      tell(`Saved ${link.host}/${link.code}`);
      await navigate({ to: '/app/links/$id', params: { id } });
    },
  });
  const [country, setCountry] = useState('other');
  const [device, setDevice] = useState('phone');

  return (
    <form {...props} className="flex flex-col gap-5">
      <h1 className="-mt-3 font-head text-[clamp(22px,3vw,26px)] leading-[1.3] font-semibold tracking-[-0.01em] [overflow-wrap:anywhere]">
        Where {link.host}/{link.code} goes
      </h1>
      <Card component="section" pb={24} className="gap-3.5">
        <div>
          <h2 className="text-base font-semibold">By country or device</h2>
          <p className="mt-1 text-mut">Checked from the top. The first one that fits is used.</p>
          {site.data && !site.data.knowsCountries && (
            <p className="mt-1 text-warn">
              This server has no country database yet, so rules with a country never fit. Its README says how to add one.
            </p>
          )}
        </div>
        <form.Field name="rules" mode="array">
          {(list) => (
            <>
              {list.state.value.length > 0 && (
                <ol className="flex flex-col divide-y divide-line border-t border-line">
                  {list.state.value.map((_, i) => (
                    <li key={i} className="flex flex-wrap items-start gap-2.5 py-3.5">
                      <form.Field name={`rules[${i}].country`}>
                        {(f) => (
                          <Select
                            aria-label={`Country for rule ${i + 1}`}
                            className="flex-[1_1_170px]"
                            searchable
                            data={[{ value: ANY, label: 'Any country' }, ...COUNTRIES]}
                            value={f.state.value || ANY}
                            onChange={(v) => {
                              f.handleChange(!v || v === ANY ? '' : v);
                              // What was missing here is said at the address.
                              void form.validateField(`rules[${i}].url`, 'change');
                            }}
                          />
                        )}
                      </form.Field>
                      <form.Field name={`rules[${i}].device`}>
                        {(f) => (
                          <Select
                            aria-label={`Device for rule ${i + 1}`}
                            className="flex-[1_1_140px]"
                            data={[{ value: ANY, label: 'Any device' }, ...DEVICES]}
                            value={f.state.value || ANY}
                            onChange={(v) => {
                              f.handleChange(!v || v === ANY ? '' : v);
                              // What was missing here is said at the address.
                              void form.validateField(`rules[${i}].url`, 'change');
                            }}
                          />
                        )}
                      </form.Field>
                      <form.Field name={`rules[${i}].url`}>
                        {(f) => (
                          <TextInput
                            {...text(f)}
                            type="url"
                            aria-label={`Address for rule ${i + 1}`}
                            placeholder="https://"
                            className="flex-[999_1_220px]"
                          />
                        )}
                      </form.Field>
                      <ActionIcon mt={2} onClick={() => list.removeValue(i)} aria-label={`Remove rule ${i + 1}`}>
                        <Icon name="close" />
                      </ActionIcon>
                    </li>
                  ))}
                </ol>
              )}
              <Button
                variant="default"
                className="self-start"
                leftSection={<Icon name="plus" size={18} />}
                onClick={() => list.pushValue({ country: '', device: '', url: '' })}
              >
                Add a rule
              </Button>
            </>
          )}
        </form.Field>
      </Card>

      <Card component="section" pb={24} className="gap-3.5">
        <form.Field name="sides" mode="array">
          {(list) => {
            const many = list.state.value.length > 1;
            return (
              <>
                <div>
                  <h2 className="text-base font-semibold">Everyone else</h2>
                  <p className="mt-1 text-mut">
                    {many
                      ? 'Split by weight. Two addresses with the same weight get the same number of people.'
                      : 'Used when no rule fits.'}
                  </p>
                </div>
                {many && (
                  <form.Subscribe selector={(s) => s.values}>
                    {(plan) => (
                      <div aria-hidden className="flex h-3.5 gap-0.5 overflow-hidden rounded">
                        {plan.sides.map((s, i) => (
                          <div key={i} className="min-w-0.5 bg-bar" style={{ flex: `${Number(s.weight) || 0} 1 0`, opacity: FADES[i % 4] }} />
                        ))}
                      </div>
                    )}
                  </form.Subscribe>
                )}
                <ul className="flex flex-col gap-3">
                  {list.state.value.map((_, i) => (
                    <li key={i} className="flex flex-wrap items-start gap-2.5">
                      <form.Field name={`sides[${i}].url`}>
                        {(f) => (
                          <TextInput
                            {...text(f)}
                            type="url"
                            aria-label={`Address ${i + 1}`}
                            placeholder="https://"
                            className="flex-[999_1_260px]"
                          />
                        )}
                      </form.Field>
                      {many && (
                        <div className="flex min-h-12 items-center gap-2.5">
                          <span aria-hidden className="size-3.5 rounded bg-bar" style={{ opacity: FADES[i % 4] }} />
                          <form.Field name={`sides[${i}].weight`}>
                            {(f) => (
                              // biome-ignore lint: the label holds its input
                              <label className="flex items-center gap-2 text-mut">
                                Weight
                                <NumberInput
                                  w={92}
                                  min={1}
                                  max={1000}
                                  allowDecimal={false}
                                  value={f.state.value}
                                  onChange={f.handleChange}
                                  error={!!problem(f)}
                                />
                              </label>
                            )}
                          </form.Field>
                          <form.Subscribe selector={(s) => s.values}>
                            {(plan) => {
                              const side = plan.sides[i];
                              return (
                                <strong className="w-[46px] text-right tabular-nums">
                                  {side && Math.round(shareOf(side, plan) * 100)}%
                                </strong>
                              );
                            }}
                          </form.Subscribe>
                          <ActionIcon onClick={() => list.removeValue(i)} aria-label={`Remove address ${i + 1}`}>
                            <Icon name="close" />
                          </ActionIcon>
                        </div>
                      )}
                    </li>
                  ))}
                </ul>
                <Button
                  variant="default"
                  className="self-start"
                  leftSection={<Icon name="plus" size={18} />}
                  onClick={() => list.pushValue({ url: '', weight: 1 })}
                >
                  Split between more addresses
                </Button>
              </>
            );
          }}
        </form.Field>
      </Card>

      <Card component="section" className="flex-row! flex-wrap items-center gap-x-6 gap-y-3">
        <div className="flex flex-[1_1_300px] flex-col gap-2.5">
          <h2 className="text-base font-semibold">Try it</h2>
          <div className="flex flex-wrap gap-2.5">
            <Select
              aria-label="Visitor’s country"
              className="flex-[1_1_140px]"
              searchable
              data={[{ value: 'other', label: 'Other country' }, ...COUNTRIES]}
              value={country}
              onChange={(v) => setCountry(v ?? 'other')}
            />
            <Select
              aria-label="Visitor’s device"
              className="flex-[1_1_126px]"
              data={DEVICES}
              value={device}
              onChange={(v) => setDevice(v ?? 'phone')}
            />
          </div>
        </div>
        <div aria-live="polite" className="min-w-0 flex-[2_1_280px]">
          <form.Subscribe selector={(s) => s.values}>
            {(plan) =>
              outcome(plan, country, device).map((o, i) => (
                <p key={i} className="my-1 [overflow-wrap:anywhere]">
                  <strong>{o.share === undefined ? 'Goes to' : `${Math.round(o.share * 100)}% go to`}</strong>{' '}
                  {bare(o.url) || 'an address you haven’t entered yet'}
                </p>
              ))
            }
          </form.Subscribe>
        </div>
      </Card>
      <div className="flex flex-wrap gap-2.5">
        <form.Subscribe selector={(s) => s.isSubmitting}>
          {(busy) => (
            <Button type="submit" h={44} px={28} loading={busy}>
              Save changes
            </Button>
          )}
        </form.Subscribe>
        <Button component={To} to="/app/links/$id" params={{ id } as never} variant="default" h={44}>
          Cancel
        </Button>
      </div>
    </form>
  );
}
