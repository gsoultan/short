import type { IconName } from './icons';

export interface Place {
  to: string;
  name: string;
  icon: IconName;
}

interface Group {
  name?: string;
  /** Only the server's admin sees these. */
  admin?: boolean;
  places: Place[];
}

export const SETTINGS: Place = { to: '/app/settings', name: 'Settings', icon: 'settings' };

/** The pages in the menu. A new page needs a line here and its route. */
export const GROUPS: Group[] = [
  {
    places: [
      { to: '/app', name: 'Links', icon: 'links' },
      { to: '/app/domains', name: 'Domains', icon: 'domains' },
    ],
  },
  {
    name: 'For programs',
    places: [
      { to: '/app/webhooks', name: 'Webhooks', icon: 'webhooks' },
      { to: '/app/api-keys', name: 'API keys', icon: 'key' },
    ],
  },
  {
    name: 'Server',
    admin: true,
    places: [{ to: '/app/safety', name: 'Safety', icon: 'shield' }],
  },
];

export const groupsFor = (isAdmin = false) => GROUPS.filter((g) => isAdmin || !g.admin);

// A link's clicks, its rules and the import page belong to Links.
export const isLinks = (path: string) => /^\/app(\/?$|\/links|\/import)/.test(path);

export const isAt = (path: string, to: string) => (to === '/app' ? isLinks(path) : path.startsWith(to));
