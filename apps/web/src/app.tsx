import { useEffect, useRef, useState } from 'preact/hooks';
import Router, { route } from 'preact-router';

import { AppStatus } from './components/app-status';
import { DevelopmentIdentity } from './components/development-identity';
import { Feedback } from './components/feedback';
import { InstallApp } from './components/install';
import { NotFound } from './components/not-found';
import { Notifications } from './components/notifications';
import { Avatar, Badge, ErrorBox, Icon, Loading } from './components/ui';
import { type WorkspaceOption, WorkspacePicker } from './components/workspace-picker';
import { Audit, Lists, Organization, Reports, Settings } from './features/administration';
import { Dashboard } from './features/dashboard';
import { Applications, Interviews, Positions } from './features/hiring';
import { People } from './features/people';
import { Requests } from './features/requests';
import { Schedules } from './features/schedules';
import { Terms } from './features/terms';
import { Volunteers } from './features/volunteers';
import { WorkspaceMembers } from './features/workspaces/members-page';
import { WorkspaceTransfer } from './features/workspaces/transfer-page';
import { AuthContext } from './lib/auth';
import { refresh } from './lib/events';
import { nav } from './lib/navigation';
import { can } from './lib/permissions';
import { disablePush } from './lib/push';
import { confirmNavigation } from './lib/unsaved';
import { api, apiForWorkspace, getWorkspace, setCsrf, setWorkspace } from './services/api-client';
import { authenticate } from './services/auth-service';
import type { Identity } from './types/api';

export function App() {
  const [identity, setIdentity] = useState<Identity>();
  const [error, setError] = useState('');
  const [currentUrl, setCurrentUrl] = useState(location.pathname + location.search);
  const path = currentUrl.split('?')[0];
  const [mobile, setMobile] = useState(false);
  const [search, setSearch] = useState('');
  const [switching, setSwitching] = useState(false);
  const [workspaces, setWorkspaces] = useState<WorkspaceOption[]>([]);
  const sidebar = useRef<HTMLElement>(null);
  async function boot() {
    setError('');
    try {
      setIdentity(await authenticate());
    } catch (e) {
      setError((e as Error).message);
    }
  }
  useEffect(() => {
    void boot();
  }, []);
  const identityId = identity?.user.id;
  useEffect(() => {
    if (!identityId) return;
    let alive = true;
    const load = () => {
      void api<WorkspaceOption[]>('/workspaces')
        .then((items) => {
          if (alive) setWorkspaces(items);
        })
        .catch((e: Error) => {
          if (alive) setError(e.message);
        });
    };
    load();
    window.addEventListener('purrsonnel:refresh', load);
    return () => {
      alive = false;
      window.removeEventListener('purrsonnel:refresh', load);
    };
  }, [identityId]);
  useEffect(() => {
    const update = () => {
      void api<Identity>('/auth/me')
        .then((next) => {
          setIdentity((prior) =>
            prior?.user.id === next.user.id &&
            (!getWorkspace() || next.workspace_id === getWorkspace())
              ? next
              : prior,
          );
        })
        .catch(() => {});
    };
    window.addEventListener('purrsonnel:refresh', update);
    return () => window.removeEventListener('purrsonnel:refresh', update);
  }, []);
  useEffect(() => {
    if (!mobile) return;
    const old = document.activeElement as HTMLElement | null;
    const main = document.querySelector('.main-shell');
    const overflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    main?.setAttribute('inert', '');
    sidebar.current?.querySelector<HTMLElement>('a')?.focus();
    const key = (event: KeyboardEvent) => {
      if (document.querySelector('[role=dialog]')) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        setMobile(false);
      }
      if (event.key === 'Tab') {
        const items = sidebar.current?.querySelectorAll<HTMLElement>(
          'a[href],button:not([disabled]),select',
        );
        if (!items?.length) return;
        const first = items[0],
          last = items[items.length - 1];
        if (event.shiftKey && document.activeElement === first) {
          event.preventDefault();
          last.focus();
        } else if (!event.shiftKey && document.activeElement === last) {
          event.preventDefault();
          first.focus();
        }
      }
    };
    const resize = () => {
      if (!matchMedia('(max-width: 720px)').matches) setMobile(false);
    };
    document.addEventListener('keydown', key);
    window.addEventListener('resize', resize);
    return () => {
      document.body.style.overflow = overflow;
      main?.removeAttribute('inert');
      document.removeEventListener('keydown', key);
      window.removeEventListener('resize', resize);
      if (old?.isConnected) old.focus();
    };
  }, [mobile]);
  if (error && !identity)
    return (
      <>
        <AppStatus />
        <div class="boot">
          <img src="/branding/favicon.svg" width="64" alt="Purrsonnel" />
          <h1>Let’s get connected.</h1>
          <p>
            Check your connection and try again. If this keeps happening, contact your team
            administrator.
          </p>
          <ErrorBox message={error} />
          <button type="button" class="button primary" onClick={boot}>
            Try again
          </button>
          <InstallApp />
        </div>
      </>
    );
  if (!identity)
    return (
      <div class="boot">
        <img src="/branding/favicon.svg" width="64" alt="Purrsonnel" />
        <Loading />
      </div>
    );
  const current = nav.find((n) => (n.path === '/' ? path === '/' : path.startsWith(n.path)));
  async function switchWorkspace(workspaceId: string) {
    if (workspaceId === identity?.workspace_id || !confirmNavigation()) return;
    setSwitching(true);
    setError('');
    try {
      // Validate access first so a failed switch leaves the current view intact.
      const next = await apiForWorkspace<Identity>(workspaceId, '/auth/me');
      setWorkspace(workspaceId);
      setIdentity(next);
      setCsrf(next.csrf_token);
      setSearch('');
      setMobile(false);
      route('/');
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setSwitching(false);
    }
  }
  async function switchIdentity(userId: string) {
    if (!confirmNavigation()) return;
    setSwitching(true);
    setError('');
    try {
      await disablePush();
      const result = await api('/auth/dev/switch', 'POST', { user_id: userId });
      setCsrf(result.csrf_token);
      const available = await api<WorkspaceOption[]>('/workspaces');
      const currentWorkspace = getWorkspace() || identity?.workspace_id || '';
      const destination =
        available.find((item) => item.id === currentWorkspace)?.id || available[0]?.id;
      if (!destination) throw new Error('This person is not a member of an active workspace.');
      const next = await apiForWorkspace<Identity>(destination, '/auth/me');
      setWorkspace(destination);
      setWorkspaces(available);
      setIdentity(next);
      setCsrf(next.csrf_token);
      route('/');
      refresh();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setSwitching(false);
    }
  }
  return (
    <AuthContext.Provider value={identity}>
      <a class="skip-link" href="#main">
        Skip to content
      </a>
      <Feedback />
      <div class="app-shell">
        <aside
          ref={sidebar}
          class={`sidebar ${mobile ? 'is-open' : ''}`}
          aria-label="Workspace navigation"
        >
          <a class="brand" href="/" aria-label="Purrsonnel home">
            <span class="wordmark">
              <img src="/branding/purrsonnel-logo.png" alt="Purrsonnel" />
            </span>
            <span class="brand-sub">THE PEOPLE BEHIND THE MAGIC</span>
          </a>
          <WorkspacePicker
            value={identity.workspace_id || ''}
            workspaces={workspaces}
            disabled={switching}
            onChange={(id) => void switchWorkspace(id)}
          />
          <div class="nav-label">WORKSPACE</div>
          <nav aria-label="Main navigation">
            {nav
              .filter((n) => !n.permission || can(identity, n.permission))
              .map((n) => (
                <a
                  key={n.path}
                  href={n.path}
                  class={`${current?.path === n.path ? 'active' : ''} ${n.path === '/lists' ? 'nav-divider' : ''}`}
                  aria-current={current?.path === n.path ? 'page' : undefined}
                  onClick={() => setMobile(false)}
                >
                  <Icon name={n.icon} size={19} />
                  <span>{n.label}</span>
                </a>
              ))}
          </nav>
          <div class="sidebar-bottom">
            <InstallApp />
            <a
              class="profile"
              href={`/people?person=${identity.user.id}`}
              onClick={() => setMobile(false)}
            >
              <Avatar name={identity.user.display_name} />
              <div>
                <strong>{identity.user.display_name}</strong>
                <small>
                  {can(identity, 'people.bulk_update')
                    ? 'HR workspace'
                    : identity.user.level || 'Community member'}
                </small>
              </div>
              <Icon name="chevron" size={16} />
            </a>
          </div>
        </aside>
        {mobile && (
          <button
            type="button"
            class="sidebar-shade"
            aria-label="Close navigation"
            onClick={() => setMobile(false)}
          />
        )}
        <div class="main-shell">
          <header class="topbar">
            <div class="breadcrumb">
              <button
                type="button"
                class="icon-button mobile-menu"
                aria-label="Open navigation"
                aria-expanded={mobile}
                onClick={() => setMobile(true)}
              >
                <Icon name="menu" />
              </button>
              <a href="/">Workspace</a>
              <Icon name="chevron" size={13} />
              <strong>{current?.label || 'Volunteer approval'}</strong>
            </div>
            <div class="topbar-right">
              {can(identity, 'people.read') && (
                <form
                  class="global-search"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (confirmNavigation()) route(`/people?q=${encodeURIComponent(search)}`);
                  }}
                >
                  <Icon name="search" size={16} />
                  <input
                    aria-label="Search people"
                    value={search}
                    onInput={(e) => setSearch(e.currentTarget.value)}
                    placeholder="Find a person…"
                  />
                  <kbd>↵</kbd>
                </form>
              )}
              <Notifications key={`${identity.user.id}:${identity.workspace_id || ''}`} />
              <a
                class="topbar-avatar"
                href={`/people?person=${identity.user.id}`}
                aria-label="My profile"
              >
                <Avatar name={identity.user.display_name} small />
              </a>
            </div>
          </header>
          <AppStatus />
          <DevelopmentIdentity
            identity={identity}
            switching={switching}
            onSwitch={(id) => void switchIdentity(id)}
          />
          {error && <ErrorBox message={error} />}
          <main id="main" tabIndex={-1} key={`${identity.user.id}:${identity.workspace_id || ''}`}>
            <Router
              onChange={(e) => {
                const pathname = e.url.split('?')[0];
                setCurrentUrl(e.url);
                setMobile(false);
                document.title = `${nav.find((n) => n.path === pathname)?.label || (pathname === '/volunteer/approve' ? 'Volunteer approval' : 'Purrsonnel')} · Purrsonnel`;
                setTimeout(() => document.getElementById('main')?.focus(), 0);
              }}
            >
              <Dashboard path="/" />
              <Requests path="/requests" />
              <People path="/people" />
              <Organization path="/organization" />
              <Terms path="/terms" />
              <Volunteers path="/volunteer" />
              <Volunteers path="/volunteer/approve" />
              <Positions path="/positions" />
              <Applications path="/applications" />
              <Interviews path="/interviews" />
              <Schedules path="/schedules" />
              <Lists path="/lists" />
              <Settings path="/settings" />
              <WorkspaceMembers path="/workspace-members" />
              <WorkspaceTransfer path="/workspace-transfer" />
              <Audit path="/audit" />
              <Reports path="/reports" />
              <NotFound default />
            </Router>
          </main>
          <footer class="app-footer">
            <span>Purrsonnel · People make the magic happen.</span>
            <span>
              {workspaces.find((workspace) => workspace.id === identity.workspace_id)?.name ||
                'Workspace'}{' '}
              {identity.dev_mode && <Badge>Development</Badge>}
            </span>
          </footer>
          <nav class="mobile-dock" aria-label="Quick navigation">
            {[
              { path: '/', label: 'Home', icon: 'dashboard' },
              { path: '/requests', label: 'Requests', icon: 'bell' },
              { path: '/volunteer', label: 'Volunteer', icon: 'heart' },
              { path: `/people?person=${identity.user.id}`, label: 'Me', icon: 'people' },
            ].map((n) => (
              <a
                key={n.path}
                href={n.path}
                aria-current={
                  (n.path.includes('?') ? currentUrl === n.path : path === n.path)
                    ? 'page'
                    : undefined
                }
              >
                <Icon name={n.icon} size={19} />
                <span>{n.label}</span>
              </a>
            ))}
          </nav>
        </div>
      </div>
    </AuthContext.Provider>
  );
}
