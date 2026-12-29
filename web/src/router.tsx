import { callUnaryMethod } from '@connectrpc/connect-query';
import {
  createRootRoute,
  createRoute,
  createRouter,
  lazyRouteComponent,
  Link as To,
  Outlet,
  redirect,
  useLocation,
} from '@tanstack/react-router';
import { Button } from '@mantine/core';
import { accountKey, explain, forget, isSignedOut, methods, onSignedOut, queries, transport } from './api';
import type { LinksSearch } from './pages/Links';
import { Page, Trouble } from './ui/parts';
import { Shell } from './ui/Shell';

/** Only addresses of this app, so a link cannot send people elsewhere. */
const inApp = (v: unknown) => (typeof v === 'string' && /^\/app(?![^/?])/.test(v) ? v : undefined);

const root = createRootRoute({
  component: Outlet,
  notFoundComponent: () => (
    <Page>
      <Trouble message="There is no page at this address." />
      <Button component={To} to="/app" variant="default" className="self-center">
        See your links
      </Button>
    </Page>
  ),
  errorComponent: ({ error, reset }) => (
    <Page>
      <Trouble
        message={explain(error).message}
        retry={() => {
          reset();
          void router.invalidate();
        }}
      />
    </Page>
  ),
});

const landing = createRoute({
  getParentRoute: () => root,
  path: '/',
  component: lazyRouteComponent(() => import('./pages/Landing'), 'Landing'),
});

const signIn = createRoute({
  getParentRoute: () => root,
  path: '/app/sign-in',
  validateSearch: (s: Record<string, unknown>): { next?: string } => ({ next: inApp(s.next) }),
  component: lazyRouteComponent(() => import('./pages/SignIn'), 'SignIn'),
});

/** Only a new server answers here; see `/setup` in the server. */
const setup = createRoute({
  getParentRoute: () => root,
  path: '/setup',
  component: lazyRouteComponent(() => import('./pages/Setup'), 'Setup'),
});

const account = {
  queryKey: accountKey,
  queryFn: () => callUnaryMethod(transport, methods.getAccount, {}),
  networkMode: 'always' as const,
  retry: false,
};

/** Every page that needs an account. */
const app = createRoute({
  getParentRoute: () => root,
  id: '/app/in',
  beforeLoad: async ({ location }) => {
    try {
      await queries.ensureQueryData(account);
    } catch (e) {
      if (!isSignedOut(e)) throw e;
      throw redirect({ to: '/app/sign-in', search: { next: inApp(location.href) } });
    }
  },
  component: () => <Shell path={useLocation({ select: (l) => l.pathname })} />,
});

const text = (v: unknown) => (typeof v === 'string' || typeof v === 'number' ? String(v) : undefined);
const oneOf = <T extends string>(v: unknown, ...all: T[]) => all.find((x) => x === v);
const isId = (v: string | undefined) => !!v && /^\d{1,18}$/.test(v);

const links = createRoute({
  getParentRoute: () => app,
  path: '/app',
  validateSearch: (s: Record<string, unknown>): LinksSearch => ({
    q: text(s.q),
    show: oneOf(s.show, 'active', 'expired', 'blocked'),
    sort: oneOf(s.sort, 'clicks'),
    edit: isId(text(s.edit)) ? text(s.edit) : undefined,
  }),
  component: lazyRouteComponent(() => import('./pages/Links'), 'Links'),
});

const params = {
  parse: ({ id }: { id: string }) => {
    if (!isId(id)) throw new Error('no such link');
    return { id };
  },
};
const clicks = createRoute({
  getParentRoute: () => app,
  path: '/app/links/$id',
  params,
  component: lazyRouteComponent(() => import('./pages/Clicks'), 'Clicks'),
});
const routes = createRoute({
  getParentRoute: () => app,
  path: '/app/links/$id/routes',
  params,
  component: lazyRouteComponent(() => import('./pages/Routes'), 'Routes'),
});
const imports = createRoute({
  getParentRoute: () => app,
  path: '/app/import',
  component: lazyRouteComponent(() => import('./pages/Import'), 'Import'),
});
const domains = createRoute({
  getParentRoute: () => app,
  path: '/app/domains',
  component: lazyRouteComponent(() => import('./pages/Domains'), 'Domains'),
});
const webhooks = createRoute({
  getParentRoute: () => app,
  path: '/app/webhooks',
  component: lazyRouteComponent(() => import('./pages/Webhooks'), 'Webhooks'),
});
const apiKeys = createRoute({
  getParentRoute: () => app,
  path: '/app/api-keys',
  component: lazyRouteComponent(() => import('./pages/ApiKeys'), 'ApiKeys'),
});
const settings = createRoute({
  getParentRoute: () => app,
  path: '/app/settings',
  component: lazyRouteComponent(() => import('./pages/Settings'), 'Settings'),
});
const users = createRoute({
  getParentRoute: () => app,
  path: '/app/users',
  component: lazyRouteComponent(() => import('./pages/Users'), 'Users'),
});
const safety = createRoute({
  getParentRoute: () => app,
  path: '/app/safety',
  component: lazyRouteComponent(() => import('./pages/Safety'), 'Safety'),
});
const metrics = createRoute({
  getParentRoute: () => app,
  path: '/app/metrics',
  component: lazyRouteComponent(() => import('./pages/Metrics'), 'Metrics'),
});
const about = createRoute({
  getParentRoute: () => app,
  path: '/app/about',
  component: lazyRouteComponent(() => import('./pages/About'), 'About'),
});

export const router = createRouter({
  routeTree: root.addChildren([
    landing,
    signIn,
    setup,
    app.addChildren([links, clicks, routes, imports, domains, webhooks, apiKeys, settings, users, safety, metrics, about]),
  ]),
  defaultPreload: 'intent',
  scrollRestoration: true,
});

declare module '@tanstack/react-router' {
  interface Register {
    router: typeof router;
  }
}

// A session can end while a page is open.
onSignedOut(() => {
  const { pathname, href } = router.state.location;
  if (!pathname.startsWith('/app/') && pathname !== '/app') return;
  if (pathname === '/app/sign-in') return;
  queries.removeQueries({ queryKey: account.queryKey });
  // Another tab may have signed out, so nothing of the account is kept.
  void router.navigate({ to: '/app/sign-in', search: { next: inApp(href) } }).then(forget);
});
