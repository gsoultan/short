import { useQuery } from '@connectrpc/connect-query';
import { Button, Card, PasswordInput, SegmentedControl, Switch, TextInput, Title } from '@mantine/core';
import { Navigate, useRouter } from '@tanstack/react-router';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { accountKey, api, explain, forget, methods, queries } from '../api';
import { text, useFields } from '../form';
import type { ServerInfo } from '../gen/short_pb';
import { emailProblem, newPasswordProblem } from '../lib/check';
import { KEEP, size } from '../lib/format';
import { Alone, Pill } from '../ui/parts';

const STEPS = ['code', 'admin', 'database', 'access'] as const;
type Step = (typeof STEPS)[number];

/** Less than this is soon full. */
const LITTLE = 1_000_000_000n;

const Part = ({ name, about, children }: { name: string; about: string; children: ReactNode }) => (
  <li className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 border-t border-line px-4 py-3.5">
    <div>
      <div className="font-semibold">{name}</div>
      <div className="text-[15px] text-mut">{about}</div>
    </div>
    {children}
  </li>
);

const Database = ({ server }: { server: ServerInfo }) => (
  <div className="overflow-clip rounded-[10px] border border-line">
    <div className="bg-soft px-4 py-3.5">
      <div className="text-[15px] text-mut">Folder</div>
      <div className="code">{server.folder}</div>
    </div>
    <ul>
      <Part name="Links and accounts" about="SQLite">
        <Pill tone="good">Ready</Pill>
      </Part>
      <Part name="Click history" about="TalusDB">
        <Pill tone="good">Ready</Pill>
      </Part>
      {server.freeBytes > 0n && (
        <Part name="Free space" about="On the disk with this folder">
          {server.freeBytes < LITTLE ? (
            <Pill tone="bad">Only {size(server.freeBytes)}</Pill>
          ) : (
            <span className="font-semibold">{size(server.freeBytes)}</span>
          )}
        </Part>
      )}
    </ul>
  </div>
);

const Choice = ({ name, about, fixed, on, set }: { name: string; about: string; fixed?: string; on: boolean; set: (on: boolean) => void }) => (
  <Switch
    label={name}
    description={fixed ? `Set by ${fixed} on the server.` : about}
    disabled={!!fixed}
    checked={on}
    onChange={(e) => set(e.currentTarget.checked)}
    labelPosition="left"
    className="border-t border-line py-[18px]"
    styles={{
      body: { justifyContent: 'space-between', alignItems: 'center', gap: 24 },
      labelWrapper: { flex: 1 },
      label: { fontSize: 16, fontWeight: 600, padding: 0, color: 'var(--ink)' },
      description: { fontSize: 15, marginTop: 0, color: 'var(--mut)' },
    }}
  />
);

const TITLES: Record<Step, [string, string]> = {
  code: ['Set up short', 'This server is new. To show that it’s yours, enter the code it wrote to its log when it started.'],
  admin: ['Make the admin account', 'You’ll sign in with this. The admin also decides who else can use the server.'],
  database: ['Check the database', 'It’s built in, so there’s nothing to install. Everything is kept in one folder on this server.'],
  access: ['Who can use it?', 'You can change both later under Settings.'],
};

export function Setup() {
  const router = useRouter();
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const [step, setStep] = useState<Step>('code');
  const [server, setServer] = useState<ServerInfo>();
  // The link in the log has the code after its #.
  const [linked] = useState(() => decodeURIComponent(location.hash.slice(1)));
  const title = useRef<HTMLHeadingElement>(null);
  const at = STEPS.indexOf(step);

  const go = (to: Step) => {
    flushSync(() => setStep(to));
    title.current?.focus();
  };

  const { form, props } = useFields({
    initial: { code: linked, email: '', password: '', keep: '365', signUp: false, anonymous: false },
    check: (v) => {
      if (step === 'code') return { code: v.code.trim() ? '' : 'Enter the code from the log.' };
      if (step === 'admin') return { email: emailProblem(v.email), password: newPasswordProblem(v.password) };
      return {};
    },
    save: async (v) => {
      if (step === 'code') {
        const found = await api.checkSetup({ code: v.code });
        setServer(found);
        form.setFieldValue('signUp', found.allowSignUp);
        form.setFieldValue('anonymous', found.allowAnonymous);
        return go('admin');
      }
      const next = STEPS[at + 1];
      if (next) return go(next);
      try {
        const account = await api.finishSetup({
          code: v.code,
          email: v.email.trim(),
          password: v.password,
          retentionDays: Number(v.keep),
          allowSignUp: v.signUp,
          allowAnonymous: v.anonymous,
        });
        await forget();
        queries.setQueryData(accountKey, account);
        await router.navigate({ to: '/app', replace: true });
      } catch (e) {
        // Back to where the mistake is, for the form to show it there.
        const { fields } = explain(e);
        if (fields.code) go('code');
        else if (fields.email || fields.password) go('admin');
        throw e;
      }
    },
  });

  const started = useRef(false);
  useEffect(() => {
    if (!linked || started.current) return;
    started.current = true;
    history.replaceState(history.state, '', location.pathname);
    void form.handleSubmit();
  }, [linked, form]);

  if (site.data?.needsSetup === false) return <Navigate to="/app" replace />;

  const [name, about] = TITLES[step];
  return (
    <Alone>
      <Card component="form" {...props} px={28} py={32} className="w-full max-w-[520px] gap-6">
        <div className="flex flex-col gap-1.5">
          {at > 0 && <p className="text-[15px] font-semibold text-pri">Step {at} of 3</p>}
          <Title fz={28} ref={title} tabIndex={-1} className="outline-none!">
            {name}
          </Title>
          <p className="text-mut">{about}</p>
        </div>

        {step === 'code' && (
          <>
            <form.Field name="code">
              {(f) => (
                <TextInput
                  {...text(f)}
                  label="Setup code"
                  autoComplete="off"
                  autoCapitalize="characters"
                  spellCheck={false}
                  classNames={{ input: 'code' }}
                />
              )}
            </form.Field>
            <div className="flex flex-col gap-1.5 rounded-[10px] bg-soft px-4 py-3.5 text-[15px]">
              <span className="font-semibold">Where to find it</span>
              <code className="code text-sm">journalctl -u short</code>
              <code className="code text-sm">docker logs short</code>
              <span className="text-mut">The log also has a link that fills in the code for you.</span>
            </div>
          </>
        )}

        {step === 'admin' && (
          <>
            <form.Field name="email">{(f) => <TextInput {...text(f)} label="Email" type="email" autoComplete="email" />}</form.Field>
            <form.Field name="password">
              {(f) => (
                <PasswordInput
                  {...text(f)}
                  label="Password"
                  autoComplete="new-password"
                  inputWrapperOrder={['label', 'input', 'description', 'error']}
                  description="At least 10 characters. It can’t be reset by email, so keep it somewhere safe."
                />
              )}
            </form.Field>
          </>
        )}

        {step === 'database' && server && (
          <>
            <Database server={server} />
            <div className="flex flex-col gap-2">
              <span className="font-semibold">Keep click history for</span>
              <form.Field name="keep">
                {(f) => (
                  <SegmentedControl
                    aria-label="Keep click history for"
                    className="self-start"
                    data={KEEP}
                    value={f.state.value}
                    onChange={f.handleChange}
                  />
                )}
              </form.Field>
              <p className="text-[15px] text-mut">Older clicks are deleted. Each link’s total stays.</p>
            </div>
            <p className="text-[15px] text-mut">
              To use another folder, set <code className="code">DATA_DIR</code> and start the server again.
            </p>
          </>
        )}

        {step === 'access' && (
          <div>
            <form.Field name="signUp">
              {(f) => (
                <Choice
                  name="Anyone can make an account"
                  about="When this is off, only you can sign in."
                  fixed={server?.signUpIsFixed ? 'ALLOW_SIGN_UP' : undefined}
                  on={f.state.value}
                  set={f.handleChange}
                />
              )}
            </form.Field>
            <form.Field name="anonymous">
              {(f) => (
                <Choice
                  name="Visitors can shorten links"
                  about="Without an account, on the front page."
                  fixed={server?.anonymousIsFixed ? 'ALLOW_ANONYMOUS' : undefined}
                  on={f.state.value}
                  set={f.handleChange}
                />
              )}
            </form.Field>
          </div>
        )}

        <form.Subscribe selector={(s) => s.isSubmitting}>
          {(busy) => (
            <div className="flex gap-3">
              {at > 1 && (
                <Button variant="default" h={52} disabled={busy} onClick={() => go(STEPS[at - 1] ?? 'admin')}>
                  Back
                </Button>
              )}
              <Button type="submit" h={52} className="flex-1" loading={busy}>
                {step === 'access' ? 'Finish setup' : 'Continue'}
              </Button>
            </div>
          )}
        </form.Subscribe>
      </Card>
    </Alone>
  );
}
