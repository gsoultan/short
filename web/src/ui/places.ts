import type { IconName } from './icons';
import type { useMay } from './role';

type May = ReturnType<typeof useMay>;

export interface Place {
  to: string;
  name: string;
  icon: IconName;
  /** What someone must be allowed to do to see it. */
  may?: 'connect' | 'administer';
}

interface Group {
  name?: string;
  places: Place[];
}

export const SETTINGS: Place = { to: '/app/settings', name: 'Settings', icon: 'settings' };
export const ABOUT: Place = { to: '/app/about', name: 'About', icon: 'info' };

/** The pages in the menu. A new page needs a line here and its route. */
const GROUPS: Group[] = [
  {
    places: [
      { to: '/app', name: 'Links', icon: 'links' },
      { to: '/app/domains', name: 'Domains', icon: 'domains', may: 'connect' },
    ],
  },
  {
    name: 'For programs',
    places: [
      { to: '/app/webhooks', name: 'Webhooks', icon: 'webhooks', may: 'connect' },
      { to: '/app/api-keys', name: 'API keys', icon: 'key' },
    ],
  },
  {
    name: 'Server',
    places: [
      { to: '/app/metrics', name: 'Metrics', icon: 'chart', may: 'administer' },
      { to: '/app/users', name: 'Users', icon: 'users', may: 'administer' },
      { to: '/app/safety', name: 'Safety', icon: 'shield', may: 'administer' },
    ],
  },
];

export const groupsFor = (may: May) =>
  GROUPS.map((g) => ({ ...g, places: g.places.filter((p) => !p.may || may[p.may]) })).filter((g) => g.places.length);

// A link's clicks, its rules and the import page belong to Links.
export const isLinks = (path: string) => /^\/app(\/?$|\/links|\/import)/.test(path);

export const isAt = (path: string, to: string) => (to === '/app' ? isLinks(path) : path.startsWith(to));
