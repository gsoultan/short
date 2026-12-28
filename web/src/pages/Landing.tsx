import { Button } from '@mantine/core';
import { Link as To } from '@tanstack/react-router';
import { Icon, type IconName } from '../ui/icons';
import { Logo } from '../ui/parts';

const REASONS: [IconName, string, string][] = [
  ['bolt', 'Fast redirects', 'Popular links are served straight from memory by a single Rust program.'],
  ['shield', 'Safe by default', 'Links are checked for phishing before they go live, and again later. Add + to any short link to see where it leads.'],
  ['chart', 'Private analytics', 'Clicks, referrers, countries and devices, with no third-party trackers.'],
  ['scripts', 'Made for scripts too', 'Create links from your own programs with an API key.'],
];

export function Landing() {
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
        <Button component={To} to="/app" h={52} px={28} fz={16}>
          Sign in to shorten links
        </Button>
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
