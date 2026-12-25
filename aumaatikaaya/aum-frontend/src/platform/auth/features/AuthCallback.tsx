import { useEffect, useState } from 'react';
import { Navigate } from 'react-router-dom';

import { AUTH_PROVIDER } from '@/config';
import {
  activeOrgFromToken,
  completeZitadelLogin,
  discardUnscopedSession,
  membershipsFromToken,
  type ZitadelMembership,
} from '@/platform/auth/zitadel-auth';
import { useAuthStore } from '@/platform/auth/auth';

type Phase = 'working' | 'choosing' | 'switching' | 'done' | 'failed';

function Busy({ message }: { message: string }) {
  return (
    <div className="flex min-h-screen items-center justify-center">
      <p className="text-sm text-slate-500">{message}</p>
    </div>
  );
}

/**
 * Organisation chooser shown when the token proves membership of more than one
 * organisation and carries no active tenant.
 *
 * The list comes from the token's roles claim, never from the client, and the
 * choice is applied by starting a new authorization scoped to that
 * organisation — one token, one tenant.
 */
export function OrganizationPicker({
  memberships,
  onSelect,
  disabled,
}: {
  memberships: ZitadelMembership[];
  onSelect: (orgId: string) => void;
  disabled?: boolean;
}) {
  const [selected, setSelected] = useState(memberships[0]?.orgId ?? '');

  return (
    <div className="flex min-h-screen items-center justify-center px-4">
      <div className="w-full max-w-md rounded-[28px] border border-slate-200/80 bg-white/90 p-8 shadow-xl">
        <p className="text-[11px] font-semibold uppercase tracking-[0.28em] text-slate-500">
          BijMantra
        </p>
        <h1 className="mt-3 text-2xl font-semibold text-slate-900">Choose your organization</h1>
        <p className="mt-2 text-sm leading-6 text-slate-600">
          You belong to {memberships.length} organizations. Your access is scoped to the one you
          pick.
        </p>

        <label htmlFor="org-picker" className="mt-6 block text-[11px] font-semibold uppercase tracking-[0.22em] text-slate-500">
          Organization
        </label>
        <select
          id="org-picker"
          className="mt-2 w-full rounded-2xl border border-slate-200 bg-white px-4 py-3 text-slate-900"
          value={selected}
          disabled={disabled}
          onChange={(event) => setSelected(event.target.value)}
        >
          {memberships.map((membership) => (
            <option key={membership.orgId} value={membership.orgId}>
              {membership.domain} — {membership.roles.join(', ')}
            </option>
          ))}
        </select>

        <button
          type="button"
          className="mt-6 w-full rounded-2xl bg-emerald-900 px-6 py-3 text-sm font-semibold text-white disabled:opacity-50"
          disabled={disabled || !selected}
          onClick={() => onSelect(selected)}
        >
          Continue
        </button>
      </div>
    </div>
  );
}

/** OIDC redirect target: completes the code+PKCE exchange, then enters the app. */
export function AuthCallback() {
  const [phase, setPhase] = useState<Phase>('working');
  const [memberships, setMemberships] = useState<ZitadelMembership[]>([]);
  const initializeAuth = useAuthStore((state) => state.initializeAuth);
  const loginWithIdentityProvider = useAuthStore((state) => state.loginWithIdentityProvider);

  useEffect(() => {
    let cancelled = false;

    async function complete() {
      try {
        if (AUTH_PROVIDER !== 'zitadel') {
          await initializeAuth();
          if (!cancelled) setPhase('done');
          return;
        }

        const session = await completeZitadelLogin();
        const token = session.token;
        const proven = membershipsFromToken(token);
        const active = activeOrgFromToken(token);

        if (active) {
          // Scoped token: identity and tenant both established.
          if (!cancelled) await initializeAuth();
          if (!cancelled) setPhase('done');
          return;
        }

        if (proven.length === 0) {
          if (!cancelled) setPhase('failed');
          return;
        }

        // The discovery token must never become the session: it has no tenant,
        // so every API call with it would be denied.
        await discardUnscopedSession();

        if (cancelled) return;
        setMemberships(proven);
        setPhase('choosing');

        // Exactly one organization: no choice to make, just complete the scope.
        if (proven.length === 1) {
          await loginWithIdentityProvider(proven[0].orgId);
        }
      } catch {
        if (!cancelled) setPhase('failed');
      }
    }

    void complete();
    return () => {
      cancelled = true;
    };
  }, [initializeAuth, loginWithIdentityProvider]);

  if (phase === 'failed') {
    return <Navigate to="/login" replace />;
  }
  if (phase === 'done') {
    return <Navigate to="/gateway" replace />;
  }
  if (phase === 'choosing') {
    return (
      <OrganizationPicker
        memberships={memberships}
        disabled={false}
        onSelect={(orgId) => {
          setPhase('switching');
          void loginWithIdentityProvider(orgId);
        }}
      />
    );
  }
  return <Busy message={phase === 'switching' ? 'Switching organization…' : 'Completing sign-in…'} />;
}