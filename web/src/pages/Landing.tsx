import { Button, Card, Select, TextInput } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { Link as To, useNavigate } from '@tanstack/react-router';
import { useState } from 'react';
import { api, isSignedOut, methods } from '../api';
import { problem, text, useFields } from '../form';
import type { Link } from '../gen/short_pb';
import { aliasProblem, urlProblem } from '../lib/check';
import { bare } from '../lib/format';
import { Icon, type IconName } from '../ui/icons';
import { inDays } from '../ui/LinkForm';
import { Logo } from '../ui/parts';
import { saveQr, svgUrl } from '../ui/Qr';
import { copy } from '../ui/tell';

const PERIODS = [
  { value: '0', label: 'Never' },
  { value: '1', label: 'In 24 hours' },
  { value: '7', label: 'In 7 days' },
  { value: '30', label: 'In 30 days' },
];

const REASONS: [IconName, string, string][] = [
  ['bolt', 'Fast redirects', 'Popular links are served straight from memory by a single Rust program.'],
  ['shield', 'Safe by default', 'Links are checked for phishing before they go live, and again later. Add + to any short link to see where it leads.'],
  ['chart', 'Private analytics', 'Clicks, referrers, countries and devices, with no third-party trackers.'],
  ['scripts', 'Made for scripts too', 'Create links from your own programs with an API key.'],
];

export function Landing() {
  const [made, setMade] = useState<Link>();
  const navigate = useNavigate();
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const qr = useQuery(methods.getQrCode, { host: made?.host, code: made?.code }, { enabled: !!made });
  const { form, props } = useFields({
    initial: { url: '', alias: '', until: '0' },
    check: (v) => ({ url: urlProblem(v.url), alias: aliasProblem(v.alias.trim()) }),
    rename: (f) => (f === 'expires_at' ? 'until' : f),
    save: async (v, reset) => {
      setMade(undefined);
      try {
        setMade(await api.shortenLink({ url: v.url, alias: v.alias.trim(), expiresAt: BigInt(inDays(v.until)) }));
        reset();
      } catch (e) {
        // This server takes links from people with an account only.
        if (!isSignedOut(e)) throw e;
        await navigate({ to: '/app/sign-in' });
      }
    },
  });

  return (
    <div className="min-h-dvh bg-ground">
      <nav aria-label="Main" className="border-b border-line bg-panel">
        <div className="mx-auto flex max-w-[1184px] items-center justify-between gap-3 px-5 py-3 sm:px-8">
          <Logo to="/" />
          <div className="flex items-center gap-2 text-[15px]">
            <a href="https://github.com/gsoultan/short" className="hidden min-h-11 items-center px-3 text-mut sm:flex">
              GitHub
            </a>
            <Button component={To} to="/app" variant="ink">
              Sign in
            </Button>
          </div>
        </div>
      </nav>
      <main className="mx-auto flex max-w-[1184px] flex-col items-center gap-9 px-5 pt-12 pb-16 sm:px-8 sm:pt-[72px]">
        <div className="flex max-w-[760px] flex-col items-center gap-4 text-center">
          <h1 className="font-head text-[clamp(38px,5vw,60px)] leading-[1.05] font-bold tracking-[-0.02em]">
            Shorter links.
            <br />
            Instant redirects.
          </h1>
          <p className="text-[19px] leading-[1.55] text-mut">
            Turn any long URL into a short one you can share, track and trust. Every link is checked before it goes live.
          </p>
        </div>
        <Card
          component="form"
          {...props}
          aria-label="Shorten a link"
          py={24}
          radius={16}
          className="w-full max-w-[820px] gap-4 shadow-[0_8px_24px_rgba(24,24,27,0.06)]!"
        >
          <form.Field name="url">
            {(f) => <TextInput {...text(f)} label="Long URL" type="url" inputMode="url" autoComplete="off" placeholder="https://" />}
          </form.Field>
          <div className="flex flex-wrap items-start gap-4">
            <form.Field name="alias">
              {(f) => (
                <TextInput
                  {...text(f)}
                  className="flex-[1_1_260px]"
                  label={
                    <>
                      Custom alias <span className="font-normal text-mut">(optional)</span>
                    </>
                  }
                  placeholder="my-launch"
                  autoComplete="off"
                  autoCapitalize="none"
                  leftSection={<span className="code text-[15px]">{site.data?.host ?? '…'}/</span>}
                  leftSectionWidth={(site.data?.host.length ?? 3) * 9 + 32}
                  styles={{ section: { background: 'var(--soft)', borderRight: '1px solid var(--edge)', margin: 1, borderRadius: '9px 0 0 9px', height: 46 }, input: { paddingLeft: `${(site.data?.host.length ?? 3) * 9 + 44}px` } }}
                />
              )}
            </form.Field>
            <form.Field name="until">
              {(f) => (
                <Select
                  className="flex-[1_1_160px]"
                  label="Expires"
                  data={PERIODS}
                  value={f.state.value}
                  onChange={(v) => f.handleChange(v ?? '0')}
                  error={problem(f)}
                />
              )}
            </form.Field>
            <form.Subscribe selector={(s) => s.isSubmitting}>
              {(busy) => (
                <Button type="submit" h={48} fz={16} className="flex-[1_0_130px] sm:mt-[30px]" loading={busy}>
                  Shorten
                </Button>
              )}
            </form.Subscribe>
          </div>
        </Card>
        {made && (
          <Card
            component="section"
            aria-label="Your new link"
            radius={16}
            className="w-full max-w-[820px] flex-row! flex-wrap items-center gap-5 [--card-edge:var(--good)]"
          >
            {qr.data && (
              <img src={svgUrl(qr.data.svg)} width={96} height={96} alt={`QR code for ${made.host}/${made.code}`} className="rounded" />
            )}
            <div className="flex min-w-0 flex-[1_1_260px] flex-col gap-1">
              <div className="flex items-center gap-2 text-sm font-medium text-good">
                <Icon name="check" size={16} />
                Safety check passed
              </div>
              <a href={made.shortUrl} role="status" className="code text-[clamp(22px,2.2vw,26px)]">
                {made.host}/{made.code}
              </a>
              <div className="truncate text-sm text-mut">{bare(made.url)}</div>
            </div>
            <div className="flex gap-2.5">
              <Button variant="ink" onClick={() => copy(made.shortUrl, `${made.host}/${made.code}`)}>
                Copy
              </Button>
              <Button variant="default" disabled={!qr.data} onClick={() => qr.data && saveQr(qr.data.svg, made.code)}>
                Download QR
              </Button>
            </div>
          </Card>
        )}
        <div className="mt-8 grid w-full grid-cols-[repeat(auto-fit,minmax(min(230px,100%),1fr))] gap-x-6 gap-y-8">
          {REASONS.map(([icon, title, why]) => (
            <div key={title} className="flex flex-col gap-2.5">
              <span className="text-pri">
                <Icon name={icon} size={24} />
              </span>
              <h2 className="font-head text-[19px] leading-[1.3] font-bold">{title}</h2>
              <p className="text-[15px] leading-[1.55] text-mut">{why}</p>
            </div>
          ))}
        </div>
      </main>
    </div>
  );
}
