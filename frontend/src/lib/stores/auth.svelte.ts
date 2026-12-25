/**
 * Who is using the app: first-run setup, login, the session and logout.
 *
 * The root layout shows the setup wizard, the login form or the app according to
 * `phase`. The API client calls `sessionExpired()` when the server answers
 * `session_required`, which brings the login form back without a page reload.
 */

import { del, get, post, put, rearmSessionRedirect } from '$lib/api/client';
import { ApiError } from '$lib/api/errors';
import type { ApiKeyResponse } from '$lib/api/generated/ApiKeyResponse';
import type { ApiKeyStatusResponse } from '$lib/api/generated/ApiKeyStatusResponse';
import type { CreateViewerRequest } from '$lib/api/generated/CreateViewerRequest';
import type { ResetViewerPasswordRequest } from '$lib/api/generated/ResetViewerPasswordRequest';
import type { SessionResponse } from '$lib/api/generated/SessionResponse';
import type { SetupResponse } from '$lib/api/generated/SetupResponse';
import type { SetupStatusResponse } from '$lib/api/generated/SetupStatusResponse';
import type { UserResponse } from '$lib/api/generated/UserResponse';
import type { UserRoleDto } from '$lib/api/generated/UserRoleDto';
import type { UsersListResponse } from '$lib/api/generated/UsersListResponse';

/**
 * - `loading`: asking the server where things stand.
 * - `unreachable`: the server did not answer; offer a retry.
 * - `setup`: no account exists yet (and, after creating it, the API key is shown once).
 * - `login`: an account exists and there is no valid session.
 * - `ready`: logged in.
 */
export type AuthPhase = 'loading' | 'unreachable' | 'setup' | 'login' | 'ready';

/** Shape the recovery UI reads from `authStore.session`. */
export interface AuthSessionView {
  configured: boolean;
  authenticated: boolean;
  username: string | null;
  role: UserRoleDto | null;
}

export class AuthStore {
  phase = $state<AuthPhase>('loading');
  user = $state<UserResponse | null>(null);
  /** The Sonarr/Radarr API key returned by setup, shown once, then cleared. */
  setupApiKey = $state<string | null>(null);
  error = $state<string | null>(null);
  loggingOut = $state(false);

  /** Recovery-layout view of the session; derived from phase/user. */
  get session(): AuthSessionView {
    return {
      configured: this.phase !== 'setup',
      authenticated: this.phase === 'ready',
      username: this.user?.username ?? null,
      role: this.user?.role ?? null,
    };
  }

  get role(): UserRoleDto | null {
    return this.user?.role ?? null;
  }

  get isViewer(): boolean {
    return this.user?.role === 'viewer';
  }

  get isAdmin(): boolean {
    return this.user?.role === 'admin';
  }

  get loading(): boolean {
    return this.phase === 'loading';
  }

  /** Recovery layout's bootstrap call. */
  async refresh(): Promise<void> {
    await this.init();
  }

  /**
   * Recovery AuthGate's login/setup call.
   *
   * Setup stops here on purpose: the phase stays `setup` so the gate can show
   * the Sonarr/Radarr API key once. `finishSetup()` enters the app after that.
   */
  async submit(mode: 'login' | 'setup', username: string, password: string): Promise<void> {
    if (mode === 'setup') {
      await this.setup(username, password);
      return;
    }
    await this.login(username, password);
  }

  /** Decides the phase: setup needed, logged in, or login required. */
  async init(): Promise<void> {
    this.phase = 'loading';
    this.error = null;
    try {
      const status = await get<SetupStatusResponse>('/api/setup/status', {
        skipSessionRedirect: true,
      });
      if (status.setup_needed) {
        this.phase = 'setup';
        return;
      }
      const session = await get<SessionResponse>('/api/auth/me', { skipSessionRedirect: true });
      this.signedIn(session.user);
    } catch (error) {
      if (error instanceof ApiError && error.code === 'session_required') {
        this.signedOut();
        return;
      }
      this.phase = 'unreachable';
      this.error = error instanceof ApiError ? error.message : 'The server could not be reached.';
    }
  }

  /** Throws the server's `ApiError` (for example `auth_failed`) for the form to show. */
  async login(username: string, password: string): Promise<void> {
    const session = await post<SessionResponse>('/api/auth/login', { username, password });
    this.signedIn(session.user);
  }

  /** Creates the first account. The phase stays `setup` until the key was seen. */
  async setup(username: string, password: string): Promise<void> {
    const result = await post<SetupResponse>('/api/setup', { username, password });
    this.user = result.user;
    this.setupApiKey = result.api_key;
  }

  /** The user has seen the API key: enter the app. */
  finishSetup(): void {
    this.setupApiKey = null;
    if (this.user) this.signedIn(this.user);
    else this.signedOut();
  }

  /** Other sessions of the user end; this one gets a new cookie and stays. */
  async changePassword(currentPassword: string, newPassword: string): Promise<void> {
    await put('/api/auth/password', {
      current_password: currentPassword,
      new_password: newPassword,
    });
  }

  /** Whether a Sonarr/Radarr API key exists. Its value is never readable again. */
  async apiKeyIsSet(): Promise<boolean> {
    const status = await get<ApiKeyStatusResponse>('/api/auth/api-key');
    return status.is_set;
  }

  /** Replaces the API key and returns the new one, to be shown once. */
  async rotateApiKey(): Promise<string> {
    const result = await post<ApiKeyResponse>('/api/auth/api-key/rotate');
    return result.api_key;
  }

  /** Admin: lists all accounts (admins and read-only viewers). */
  async listUsers(): Promise<UserResponse[]> {
    const res = await get<UsersListResponse>('/api/auth/users');
    return res.users;
  }

  /** Admin: creates a read-only viewer account. */
  async createViewer(username: string, password: string): Promise<UserResponse> {
    const body: CreateViewerRequest = { username, password };
    return await post<UserResponse>('/api/auth/users', body);
  }

  /** Admin: resets a viewer account's password. */
  async resetViewerPassword(userId: number, newPassword: string): Promise<void> {
    const body: ResetViewerPasswordRequest = { new_password: newPassword };
    await put(`/api/auth/users/${userId}/password`, body);
  }

  /** Admin: deletes a viewer account and revokes its sessions. */
  async deleteViewer(userId: number): Promise<void> {
    await del(`/api/auth/users/${userId}`);
  }

  async logout(): Promise<void> {
    this.loggingOut = true;
    try {
      await post('/api/auth/logout');
    } finally {
      this.loggingOut = false;
      this.signedOut();
    }
  }

  /** The server says the session is gone: show the login form. */
  sessionExpired(): void {
    if (this.phase === 'ready') this.signedOut();
  }

  private signedIn(user: UserResponse): void {
    this.user = user;
    this.error = null;
    this.phase = 'ready';
    rearmSessionRedirect();
  }

  private signedOut(): void {
    this.user = null;
    this.phase = 'login';
  }
}

export const authStore = new AuthStore();
