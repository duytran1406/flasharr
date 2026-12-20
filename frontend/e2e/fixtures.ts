import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
	test as base,
	expect,
	type BrowserContext,
	type Page,
} from '@playwright/test';
import {
	seedSyntheticMediaDirectories,
	type SeededMediaDirectories,
} from './synthetic-media';

const E2E_DIR = path.dirname(fileURLToPath(import.meta.url));
const FRONTEND_DIR = path.resolve(E2E_DIR, '..');
const REPO_ROOT = path.resolve(FRONTEND_DIR, '..');
const STATIC_BUILD_DIR = path.join(FRONTEND_DIR, 'build');

export const E2E_ADMIN_USERNAME = 'admin';
export const E2E_ADMIN_PASSWORD = 'correct-horse-battery-staple';

export interface EphemeralFlasharrServer {
	baseURL: string;
	port: number;
	dirs: SeededMediaDirectories;
	stop: () => Promise<void>;
}

export interface BootstrappedSession {
	username: string;
	apiKey: string;
	sessionCookieName: string;
	sessionCookieValue: string;
}

export interface StrictDiagnostics {
	pageErrors: string[];
	consoleErrors: string[];
	server5xxResponses: string[];
	withExpectedUnauthorized: <T>(fn: () => Promise<T>) => Promise<T>;
	assertClean: (contextLabel: string) => void;
}

let cachedBinaryPath: string | null = null;

function resolveFlasharrBinary(): string {
	if (cachedBinaryPath && fs.existsSync(cachedBinaryPath)) {
		return cachedBinaryPath;
	}

	const envBin = process.env.FLASHARR_BIN?.trim();
	if (envBin && fs.existsSync(envBin)) {
		cachedBinaryPath = envBin;
		return envBin;
	}

	const cargoTargetDir = process.env.CARGO_TARGET_DIR?.trim();
	const candidates = [
		...(cargoTargetDir
			? [
					path.join(cargoTargetDir, 'debug', 'flasharr'),
					path.join(cargoTargetDir, 'release', 'flasharr'),
				]
			: []),
		path.join(REPO_ROOT, 'backend', 'target', 'debug', 'flasharr'),
		path.join(REPO_ROOT, 'backend', 'target', 'release', 'flasharr'),
		'/home/queen/agent-workspace/flasharr/backend/target/debug/flasharr',
		'/home/queen/agent-workspace/flasharr/backend/target/release/flasharr',
	];

	// Prefer the most recently built binary so a stale target dir is never picked over a fresh one.
	const existing = candidates
		.filter((candidate) => fs.existsSync(candidate))
		.sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs);
	if (existing.length > 0) {
		cachedBinaryPath = existing[0];
		return existing[0];
	}

	const manifestPath = path.join(REPO_ROOT, 'backend', 'Cargo.toml');
	execFileSync(
		'cargo',
		['build', '--manifest-path', manifestPath, '--bin', 'flasharr'],
		{
			cwd: REPO_ROOT,
			stdio: 'inherit',
		},
	);
	const built = path.join(REPO_ROOT, 'backend', 'target', 'debug', 'flasharr');
	if (!fs.existsSync(built)) {
		throw new Error(`Expected built flasharr binary at ${built}`);
	}
	cachedBinaryPath = built;
	return built;
}

function ensureStaticFrontendBuild(): string {
	const indexHtml = path.join(STATIC_BUILD_DIR, 'index.html');
	if (!fs.existsSync(indexHtml)) {
		execFileSync('npm', ['run', 'build'], {
			cwd: FRONTEND_DIR,
			stdio: 'inherit',
		});
	}
	return STATIC_BUILD_DIR;
}

async function allocateFreeLocalhostPort(): Promise<number> {
	return new Promise((resolve, reject) => {
		const srv = net.createServer();
		srv.unref();
		srv.on('error', reject);
		srv.listen(0, '127.0.0.1', () => {
			const addr = srv.address();
			if (!addr || typeof addr === 'string') {
				srv.close(() => reject(new Error('Could not allocate TCP port')));
				return;
			}
			const { port } = addr;
			srv.close((err) => {
				if (err) reject(err);
				else resolve(port);
			});
		});
	});
}

async function waitForServerHealth(
	baseURL: string,
	child: ChildProcess,
	getLogs: () => string,
	timeoutMs = 15_000,
): Promise<void> {
	const deadline = Date.now() + timeoutMs;
	while (Date.now() < deadline) {
		if (child.exitCode !== null) {
			throw new Error(
				`flasharr exited early with code ${child.exitCode}:\n${getLogs()}`,
			);
		}
		try {
			const res = await fetch(`${baseURL}/api/health`);
			if (res.ok) {
				return;
			}
		} catch {
			// Server still binding socket
		}
		await new Promise((r) => setTimeout(r, 60));
	}
	throw new Error(
		`Timed out waiting for ${baseURL}/api/health after ${timeoutMs}ms:\n${getLogs()}`,
	);
}

function resolveFastTempParent(): string {
	if (process.platform === 'linux' && fs.existsSync('/dev/shm')) {
		try {
			fs.accessSync('/dev/shm', fs.constants.W_OK);
			return '/dev/shm';
		} catch {
			// Fall back to os.tmpdir()
		}
	}
	return os.tmpdir();
}

export async function startEphemeralFlasharrServer(): Promise<EphemeralFlasharrServer> {
	const bin = resolveFlasharrBinary();
	const staticDir = ensureStaticFrontendBuild();
	const tempRoot = fs.mkdtempSync(
		path.join(resolveFastTempParent(), 'flasharr-e2e-'),
	);
	const dirs = seedSyntheticMediaDirectories(tempRoot);
	const port = await allocateFreeLocalhostPort();
	const baseURL = `http://127.0.0.1:${port}`;

	const env: NodeJS.ProcessEnv = {
		...process.env,
		FLASHARR_PORT: String(port),
		FLASHARR_APPDATA_DIR: dirs.data,
		FLASHARR_STATIC_DIR: staticDir,
		FLASHARR_AUTH_MODE: 'builtin',
		FLASHARR_COOKIE_SECURE: 'false',
		RUST_LOG: process.env.RUST_LOG ?? 'info',
	};
	delete env.FLASHARR_TRUSTED_PROXIES;
	delete env.FLASHARR_CORS_ORIGINS;
	delete env.TMDB_API_KEY;
	delete env.TVDB_API_KEY;

	const logChunks: string[] = [];
	const pushLog = (chunk: Buffer) => {
		logChunks.push(chunk.toString('utf8'));
		if (logChunks.length > 80) {
			logChunks.shift();
		}
	};

	const child = spawn(bin, [], {
		cwd: REPO_ROOT,
		env,
		stdio: ['ignore', 'pipe', 'pipe'],
	});
	child.stdout?.on('data', pushLog);
	child.stderr?.on('data', pushLog);

	let stopped = false;
	const stop = async () => {
		if (stopped) return;
		stopped = true;
		if (child.exitCode === null && !child.killed) {
			await new Promise<void>((resolve) => {
				const killTimer = setTimeout(() => {
					try {
						child.kill('SIGKILL');
					} catch {
						// Process already gone
					}
				}, 3_000);
				child.once('exit', () => {
					clearTimeout(killTimer);
					resolve();
				});
				try {
					child.kill('SIGTERM');
				} catch {
					clearTimeout(killTimer);
					resolve();
				}
			});
		}
		fs.rmSync(tempRoot, { recursive: true, force: true });
	};

	try {
		await waitForServerHealth(baseURL, child, () => logChunks.join(''));
	} catch (err) {
		await stop();
		throw err;
	}

	return { baseURL, port, dirs, stop };
}

/**
 * Fulfills external Google Fonts and third-party static badge logos locally so
 * Chromium never blocks or emits console errors when running in offline CI,
 * while 100% of localhost Flasharr HTTP & WebSocket traffic hits the real Rust server.
 */
export async function installExternalAssetStubs(
	context: BrowserContext,
): Promise<void> {
	const tinySvg =
		'<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"></svg>';

	await context.route(/^https?:\/\/(?!127\.0\.0\.1|localhost)/i, async (route) => {
		const url = route.request().url();
		if (url.includes('fonts.googleapis.com')) {
			await route.fulfill({
				status: 200,
				contentType: 'text/css; charset=utf-8',
				body: '/* offline e2e font stub */',
			});
			return;
		}
		if (
			url.endsWith('.svg') ||
			url.includes('themoviedb.org/assets/') ||
			url.includes('wikimedia.org/')
		) {
			await route.fulfill({
				status: 200,
				contentType: 'image/svg+xml',
				body: tinySvg,
			});
			return;
		}
		await route.fulfill({
			status: 204,
			body: '',
		});
	});
}

function parseSetCookiePair(rawSetCookie: string | null): {
	name: string;
	value: string;
} {
	if (!rawSetCookie) {
		throw new Error('Expected Set-Cookie header from POST /api/setup');
	}
	const firstSegment = rawSetCookie.split(';')[0]?.trim() ?? '';
	const eqIdx = firstSegment.indexOf('=');
	if (eqIdx <= 0) {
		throw new Error(`Malformed Set-Cookie header: ${rawSetCookie}`);
	}
	return {
		name: firstSegment.slice(0, eqIdx).trim(),
		value: firstSegment.slice(eqIdx + 1).trim(),
	};
}

/**
 * Seeds the admin account + download/library root directories via the real
 * server HTTP endpoints and injects the resulting session cookie into the
 * Playwright `BrowserContext`.
 */
export async function bootstrapAuthenticatedContext(
	server: EphemeralFlasharrServer,
	context: BrowserContext,
	options: { configureLibraryRoots?: boolean } = {},
): Promise<BootstrappedSession> {
	const configureRoots = options.configureLibraryRoots ?? true;

	const setupRes = await fetch(`${server.baseURL}/api/setup`, {
		method: 'POST',
		headers: { 'content-type': 'application/json' },
		body: JSON.stringify({
			username: E2E_ADMIN_USERNAME,
			password: E2E_ADMIN_PASSWORD,
		}),
	});
	if (!setupRes.ok) {
		const text = await setupRes.text();
		throw new Error(`POST /api/setup failed (${setupRes.status}): ${text}`);
	}
	const setCookie = setupRes.headers.get('set-cookie');
	const { name: sessionCookieName, value: sessionCookieValue } =
		parseSetCookiePair(setCookie);
	const setupJson = (await setupRes.json()) as {
		api_key: string;
		user: { username: string };
	};

	const cookieHeader = `${sessionCookieName}=${sessionCookieValue}`;

	const dlRes = await fetch(`${server.baseURL}/api/settings/downloads`, {
		method: 'PUT',
		headers: {
			'content-type': 'application/json',
			cookie: cookieHeader,
		},
		body: JSON.stringify({
			download_root: server.dirs.downloads,
			max_concurrent: 3,
			speed_limit_kib: null,
			segments_per_file: 4,
			max_reassign_kib: 512,
			auto_speed_up: false,
		}),
	});
	if (!dlRes.ok) {
		throw new Error(
			`PUT /api/settings/downloads failed (${dlRes.status}): ${await dlRes.text()}`,
		);
	}

	if (configureRoots) {
		const libRes = await fetch(`${server.baseURL}/api/settings/library`, {
			method: 'PUT',
			headers: {
				'content-type': 'application/json',
				cookie: cookieHeader,
			},
			body: JSON.stringify({
				movies_root: server.dirs.movies,
				series_root: server.dirs.tv,
				link_kind: 'hardlink',
				symlink_real_base: null,
			}),
		});
		if (!libRes.ok) {
			throw new Error(
				`PUT /api/settings/library failed (${libRes.status}): ${await libRes.text()}`,
			);
		}
	}

	await context.addCookies([
		{
			name: sessionCookieName,
			value: sessionCookieValue,
			domain: '127.0.0.1',
			path: '/',
			httpOnly: true,
			sameSite: 'Lax',
		},
	]);

	await context.addInitScript(() => {
		try {
			window.localStorage.setItem('flasharr_setup_dismissed', '1');
			window.sessionStorage.setItem('flasharr_setup_dismissed', '1');
			window.sessionStorage.setItem('vip-warn-dismissed', '1');
		} catch {
			// Ignore restricted storage contexts
		}
	});

	return {
		username: setupJson.user.username,
		apiKey: setupJson.api_key,
		sessionCookieName,
		sessionCookieValue,
	};
}

export function attachStrictDiagnostics(page: Page): StrictDiagnostics {
	const pageErrors: string[] = [];
	const consoleErrors: string[] = [];
	const server5xxResponses: string[] = [];
	let allowExpected401 = false;

	const isExpectedOfflineDiscovery503 = (url: string, status: number): boolean =>
		status === 503 && url.includes('/api/discovery/');

	page.on('pageerror', (err) => {
		pageErrors.push(`${page.url()} -> ${err.stack || err.message}`);
	});

	page.on('console', (msg) => {
		if (msg.type() !== 'error') return;
		const text = msg.text();
		const resourceUrl = msg.location().url || '';
		const netStatusMatch = text.match(
			/^Failed to load resource: the server responded with a status of (\d+)/,
		);
		if (netStatusMatch) {
			const code = Number.parseInt(netStatusMatch[1] ?? '0', 10);
			if (isExpectedOfflineDiscovery503(resourceUrl, code)) {
				return;
			}
			if (allowExpected401 && code === 401) {
				return;
			}
		}
		consoleErrors.push(`${page.url()} [${resourceUrl}] -> ${text}`);
	});

	page.on('response', (res) => {
		const status = res.status();
		if (status >= 500 && !isExpectedOfflineDiscovery503(res.url(), status)) {
			server5xxResponses.push(
				`${res.request().method()} ${res.url()} -> HTTP ${status}`,
			);
		}
	});

	return {
		pageErrors,
		consoleErrors,
		server5xxResponses,
		async withExpectedUnauthorized<T>(fn: () => Promise<T>): Promise<T> {
			allowExpected401 = true;
			try {
				return await fn();
			} finally {
				allowExpected401 = false;
			}
		},
		assertClean(contextLabel: string) {
			expect(
				pageErrors,
				`Expected 0 uncaught pageerror events (${contextLabel})`,
			).toEqual([]);
			expect(
				consoleErrors,
				`Expected 0 console.error messages (${contextLabel})`,
			).toEqual([]);
			expect(
				server5xxResponses,
				`Expected 0 HTTP 5xx responses (${contextLabel})`,
			).toEqual([]);
		},
	};
}

export async function dismissAccountWarningIfPresent(
	page: Page,
): Promise<void> {
	const dialog = page.getByRole('dialog', { name: 'Account Warning' });
	if (await dialog.isVisible({ timeout: 800 }).catch(() => false)) {
		await dialog.getByRole('button', { name: 'Dismiss for now' }).click();
		await expect(dialog).toHaveCount(0);
	}
}

export async function waitForAppShellReady(page: Page): Promise<void> {
	await expect(page.locator('.app-shell')).toBeVisible({ timeout: 20_000 });
	await expect(page.locator('.app-shell')).not.toHaveClass(/\bhidden\b/, {
		timeout: 20_000,
	});
}

export async function assertCyberDarkBackground(
	page: Page,
	routeLabel: string,
): Promise<void> {
	const colorInfo = await page.evaluate(() => {
		const parseRgb = (raw: string): [number, number, number, number] | null => {
			const m = raw.match(
				/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,/\s]+([\d.]+))?\s*\)/i,
			);
			if (!m) return null;
			return [
				Number.parseFloat(m[1]),
				Number.parseFloat(m[2]),
				Number.parseFloat(m[3]),
				m[4] !== undefined ? Number.parseFloat(m[4]) : 1,
			];
		};

		const bodyBg = window.getComputedStyle(document.body).backgroundColor;
		const htmlBg = window.getComputedStyle(
			document.documentElement,
		).backgroundColor;
		const parsedBody = parseRgb(bodyBg);
		const parsedHtml = parseRgb(htmlBg);
		const effective =
			parsedBody && parsedBody[3] > 0
				? parsedBody
				: parsedHtml && parsedHtml[3] > 0
					? parsedHtml
					: parsedBody;

		return {
			bodyBg,
			htmlBg,
			rgb: effective ? [effective[0], effective[1], effective[2]] : null,
			alpha: effective ? effective[3] : 0,
		};
	});

	expect(
		colorInfo.rgb,
		`Expected computable RGB background on ${routeLabel} (body=${colorInfo.bodyBg}, html=${colorInfo.htmlBg})`,
	).not.toBeNull();
	expect(
		colorInfo.alpha,
		`Expected opaque dark background on ${routeLabel} (body=${colorInfo.bodyBg})`,
	).toBeGreaterThan(0.85);

	const [r, g, b] = colorInfo.rgb!;
	// Cyber-Dark Elite surfaces: surface-0 #010203 (1,2,3) .. surface-3 #0e1018 (14,16,24)
	expect(
		Math.max(r, g, b),
		`Expected ultra-dark Cyber-Dark Elite background on ${routeLabel}, got rgb(${r}, ${g}, ${b})`,
	).toBeLessThanOrEqual(36);
}

export const test = base.extend<{
	flasharrServer: EphemeralFlasharrServer;
}>({
	flasharrServer: async ({ context }, use) => {
		await installExternalAssetStubs(context);
		const server = await startEphemeralFlasharrServer();
		try {
			await use(server);
		} finally {
			await server.stop();
		}
	},
});

export { expect };
