// Session state. The access token lives only in memory (api/client.ts); on page load the
// session is restored from the HttpOnly refresh cookie via POST /auth/refresh.

import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';
import { useQueryClient } from '@tanstack/react-query';

import { onSessionChange, refreshSession, setSession } from '../api/client';
import { authApi } from '../api/endpoints';
import type { AuthResponse, Role, User } from '../api/types';

interface AuthState {
  user: User | null;
  ready: boolean;
  login: (email: string, password: string) => Promise<User>;
  register: (email: string, password: string, fullName: string) => Promise<User>;
  logout: () => Promise<void>;
  hasRole: (...roles: Role[]) => boolean;
}

const AuthContext = createContext<AuthState | null>(null);

export function AuthProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();
  const [user, setUser] = useState<User | null>(null);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    const unsubscribe = onSessionChange((session) => setUser(session?.user ?? null));
    let cancelled = false;
    refreshSession().finally(() => {
      if (!cancelled) setReady(true);
    });
    return () => {
      cancelled = true;
      unsubscribe();
    };
  }, []);

  const accept = useCallback(
    (session: AuthResponse) => {
      queryClient.clear();
      setSession(session);
      return session.user;
    },
    [queryClient],
  );

  const login = useCallback(async (email: string, password: string) => accept(await authApi.login({ email: email.trim(), password })), [accept]);

  const register = useCallback(
    async (email: string, password: string, fullName: string) => accept(await authApi.register({ email: email.trim(), password, full_name: fullName.trim() })),
    [accept],
  );

  const logout = useCallback(async () => {
    try {
      await authApi.logout();
    } finally {
      setSession(null);
      queryClient.clear();
    }
  }, [queryClient]);

  const hasRole = useCallback((...roles: Role[]) => user !== null && roles.includes(user.role), [user]);

  const value = useMemo(() => ({ user, ready, login, register, logout, hasRole }), [user, ready, login, register, logout, hasRole]);
  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}

export function useAuth(): AuthState {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error('useAuth must be used inside AuthProvider');
  return ctx;
}
