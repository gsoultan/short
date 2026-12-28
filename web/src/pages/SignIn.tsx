import { useQuery } from '@connectrpc/connect-query';
import { Button, Card, PasswordInput, TextInput, Title } from '@mantine/core';
import { getRouteApi, useRouter } from '@tanstack/react-router';
import { useState } from 'react';
import { accountKey, api, forget, methods, queries } from '../api';
import { text, useFields } from '../form';
import { flush } from '../queue';
import { Logo } from '../ui/parts';

const route = getRouteApi('/app/sign-in');

export function SignIn() {
  const [wantsToJoin, setJoining] = useState(false);
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const closed = site.data?.allowSignUp === false;
  const joining = wantsToJoin && !closed;
  const { next } = route.useSearch();
  const router = useRouter();
  const title = joining ? 'Create account' : 'Sign in';
  const { form, props } = useFields({
    initial: { email: '', password: '' },
    check: (v) => ({
      email: /^\S+@\S+\.\S+$/.test(v.email.trim()) ? '' : 'Enter an email address, like you@example.com.',
      password: joining
        ? v.password.length >= 10
          ? ''
          : 'Use at least 10 characters.'
        : v.password
          ? ''
          : 'Enter your password.',
    }),
    save: async (v) => {
      const account = await api[joining ? 'signUp' : 'signIn']({ email: v.email.trim(), password: v.password });
      // Nothing of whoever was here before is shown.
      await forget();
      queries.setQueryData(accountKey, account);
      router.history.push(next ?? '/app');
      void flush();
    },
  });

  return (
    <div className="flex min-h-dvh flex-col bg-ground">
      <header className="border-b border-line bg-panel px-5 py-3 sm:px-8">
        <Logo to="/" />
      </header>
      <main className="flex flex-1 items-center justify-center px-5 py-8">
        <Card component="form" {...props} px={28} py={32} className="w-full max-w-[440px] gap-5">
          <Title fz={28}>{title}</Title>
          <form.Field name="email">
            {(f) => <TextInput {...text(f)} label="Email" type="email" autoComplete="email" />}
          </form.Field>
          <form.Field name="password">
            {(f) => (
              <PasswordInput {...text(f)} label="Password" autoComplete={joining ? 'new-password' : 'current-password'} />
            )}
          </form.Field>
          <form.Subscribe selector={(s) => s.isSubmitting}>
            {(busy) => (
              <Button type="submit" h={52} loading={busy}>
                {title}
              </Button>
            )}
          </form.Subscribe>
          {closed ? (
            <p className="text-mut">This server isn’t taking new accounts.</p>
          ) : (
            <p className="text-mut">
              {joining ? 'Already have an account?' : 'New here?'}{' '}
              <button
                type="button"
                className="min-h-11 font-bold text-ink underline"
                onClick={() => {
                  setJoining(!joining);
                  form.reset(form.state.values);
                }}
              >
                {joining ? 'Sign in' : 'Create an account'}
              </button>
            </p>
          )}
        </Card>
      </main>
    </div>
  );
}
