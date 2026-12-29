import { Button, Card } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { methods } from '../api';
import { Icon, type IconName, Mark } from '../ui/icons';
import { Await, Page } from '../ui/parts';

const REPO = 'https://github.com/gsoultan/short';
const EMAIL = 'gembit.soultan@gmail.com';

const DOES: [IconName, string, string][] = [
  ['links', 'Short links', 'With endings of your own, end dates and passwords. You can change where a link goes at any time.'],
  ['routes', 'Rules and splits', 'One link can send people elsewhere by country or device, or split them between addresses.'],
  ['chart', 'Clicks', 'Visitors, countries, devices and the sites they come from, without third-party trackers. No visitor addresses are stored.'],
  ['shield', 'Safety', 'Links are checked for phishing when they are made and again later. Add + to a short link to see where it leads.'],
  ['users', 'Teams', 'People with roles, who share one set of links.'],
  ['scripts', 'For programs', 'Your own domains, webhooks, API keys and an API.'],
];

/** What short is, and whose it is. */
export function About() {
  // Asked again each time, because the server may have been updated.
  const site = useQuery(methods.getSite);
  return (
    <Page>
      <Card component="section" className="gap-4">
        <div className="flex items-center gap-3.5">
          <span className="[&>svg]:size-12">
            <Mark />
          </span>
          <div>
            <h1 className="font-head text-[26px] leading-tight font-semibold">About short</h1>
            <Await query={site}>
              {({ version }) => (
                <p className="text-mut">{version === 'dev' ? 'Built from source' : `Version ${version}`}</p>
              )}
            </Await>
          </div>
        </div>
        <p className="max-w-[680px]">
          short is a URL shortener that you run yourself. It turns long addresses into short ones that you can share, change and count. It is
          one program with one folder of data, so your links and their clicks stay on your own server.
        </p>
      </Card>
      <Card component="section">
        <h2 className="mb-4 text-base font-semibold">What it does</h2>
        <ul className="grid gap-x-10 gap-y-5 sm:grid-cols-2">
          {DOES.map(([icon, name, what]) => (
            <li key={name} className="flex gap-3.5">
              <span className="pt-0.5 text-pri">
                <Icon name={icon} size={20} />
              </span>
              <div>
                <h3 className="font-semibold">{name}</h3>
                <p className="text-[15px] text-mut">{what}</p>
              </div>
            </li>
          ))}
        </ul>
      </Card>
      <Card component="section" className="gap-4">
        <h2 className="text-base font-semibold">Copyright</h2>
        <p className="[overflow-wrap:anywhere]">
          Copyright Gembit Soultan Shirazi &lt;
          <a href={`mailto:${EMAIL}`} className="font-semibold underline underline-offset-4">
            {EMAIL}
          </a>
          &gt;
        </p>
        <p className="max-w-[680px] text-mut">
          short is free to use under the MIT License. You may use, copy, change, share and sell it, as long as this copyright and the licence
          stay with every copy. It comes without a warranty.
        </p>
        <div className="flex flex-wrap gap-3">
          <Button component="a" href={`${REPO}/blob/main/LICENSE`} target="_blank" rel="noreferrer" variant="default">
            Read the licence
          </Button>
          <Button component="a" href={REPO} target="_blank" rel="noreferrer" variant="default">
            See the source code
          </Button>
        </div>
      </Card>
    </Page>
  );
}
