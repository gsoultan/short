import { Badge, Button, Card, Group, Loader, Text, Title } from '@mantine/core';
import { Link } from '@tanstack/react-router';
import type { ReactNode } from 'react';
import { explain } from '../api';
import { Icon, Mark } from './icons';
import { copy } from './tell';

/** The width and spacing of every page of the app. */
export const Page = ({ children }: { children: ReactNode }) => (
  <div className="mx-auto flex w-full max-w-[1120px] flex-col gap-5 px-5 pt-7 pb-14 sm:px-8">{children}</div>
);

export const Heading = ({ title, children }: { title: ReactNode; children?: ReactNode }) => (
  <div>
    <Title>{title}</Title>
    {children && <p className="mt-2 max-w-[640px] text-mut">{children}</p>}
  </div>
);

export const Logo = ({ to }: { to: '/' | '/app' }) => (
  <Link to={to} aria-label="short, home" className="inline-flex min-h-11 items-center gap-2.5 font-head text-xl font-bold">
    <Mark />
    short
  </Link>
);

/** A page with one form and no menu. */
export const Alone = ({ children }: { children: ReactNode }) => (
  <div className="flex min-h-dvh flex-col bg-ground">
    <header className="border-b border-line bg-panel px-5 py-3 sm:px-8">
      <Logo to="/" />
    </header>
    <main className="flex flex-1 items-center justify-center px-5 py-8">{children}</main>
  </div>
);

export const Back = (props: { to: '/app' } | { to: '/app/links/$id'; params: { id: string } }) => (
  <Link {...props} className="inline-flex min-h-11 items-center gap-1 self-start font-semibold">
    <Icon name="back" />
    {props.to === '/app' ? 'Links' : 'Clicks'}
  </Link>
);

export type Tone = 'good' | 'warn' | 'bad' | 'off';
const tones = { good: 'bg-goodbg! text-good!', warn: 'bg-warnbg! text-warn!', bad: 'bg-badbg! text-bad!', off: 'bg-soft! text-mut!' };

export const Pill = ({ tone, children }: { tone: Tone; children: ReactNode }) => (
  <Badge className={`${tones[tone]} h-auto! px-2.5! py-1! text-[13px]! leading-[1.3]! font-semibold! normal-case! tracking-normal! [&_*]:overflow-visible!`}>
    {children}
  </Badge>
);

/** Something shown once, to be copied now. */
export function Secret({ value, name, onHide, children }: { value: string; name: string; onHide: () => void; children: ReactNode }) {
  return (
    <Card component="section" aria-label={`Your new ${name}`} className="gap-3 [--card-edge:var(--good)]">
      <p>{children}</p>
      <div className="flex flex-wrap items-center gap-3">
        <code className="code text-lg">{value}</code>
        <Group gap={10}>
          <Button variant="ink" leftSection={<Icon name="copy" />} onClick={() => copy(value, `the ${name}`)}>
            Copy
          </Button>
          <Button variant="default" onClick={onHide}>
            I’ve saved it
          </Button>
        </Group>
      </div>
    </Card>
  );
}

/** A list with a line between its rows. */
export const Rows = ({ children, label }: { children: ReactNode; label: string }) => (
  <Card component="ul" py={0} px={20} aria-label={label} className="divide-y divide-line">
    {children}
  </Card>
);

/** Shown until `query` has something to show, or when it has failed. */
export function Await<T>({ query, children }: { query: Asked<T>; children: (data: T) => ReactNode }) {
  if (query.data !== undefined) return children(query.data);
  if (query.fetchStatus === 'paused') {
    return <Trouble message="You’re offline, and this wasn’t saved on this device yet." />;
  }
  if (query.error) return <Trouble message={explain(query.error).message} retry={() => void query.refetch()} />;
  return <Loader className="mx-auto my-16" aria-label="Loading" />;
}

interface Asked<T> {
  data: T | undefined;
  error: unknown;
  fetchStatus: string;
  refetch: () => unknown;
}

export const Trouble = ({ message, retry }: { message: string; retry?: () => void }) => (
  <Card className="items-center gap-4 py-12! text-center" role="alert">
    <Text fz={18}>{message}</Text>
    {retry && (
      <Button variant="default" leftSection={<Icon name="again" />} onClick={retry}>
        Try again
      </Button>
    )}
  </Card>
);

/** How much of the most, or of a whole. */
export const Bar = ({ part }: { part: number }) => (
  <div className="h-2 rounded bg-soft">
    <div className="h-2 min-w-0.5 rounded bg-bar" style={{ width: `${part * 100}%` }} />
  </div>
);

/** One number above a list. */
export const Figure = ({ label, code, children }: { label: string; code?: boolean; children: ReactNode }) => (
  <Card py={16} px={20} className="min-w-0">
    <div className="text-sm text-mut">{label}</div>
    <div className={`mt-1 ${code ? 'code flex min-h-9 items-center text-[17px]' : 'font-head text-[28px] leading-[1.3] font-bold'}`}>
      {children}
    </div>
  </Card>
);
