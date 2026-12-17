import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { chromium, defineConfig } from '@playwright/test';

function resolveChromiumExecutable(): string | undefined {
	const fromEnv = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE?.trim();
	if (fromEnv && fs.existsSync(fromEnv)) {
		return fromEnv;
	}

	const bundled = chromium.executablePath();
	if (bundled && fs.existsSync(bundled)) {
		return bundled;
	}

	const cacheDir = path.join(os.homedir(), '.cache', 'ms-playwright');
	if (fs.existsSync(cacheDir)) {
		const chromiumDirs = fs
			.readdirSync(cacheDir)
			.filter((entry) => /^chromium-\d+$/.test(entry))
			.sort((a, b) => {
				const revA = Number.parseInt(a.split('-')[1] ?? '0', 10);
				const revB = Number.parseInt(b.split('-')[1] ?? '0', 10);
				return revB - revA;
			});

		for (const dir of chromiumDirs) {
			for (const rel of [
				['chrome-linux64', 'chrome'],
				['chrome-linux', 'chrome'],
			]) {
				const candidate = path.join(cacheDir, dir, ...rel);
				if (fs.existsSync(candidate)) {
					return candidate;
				}
			}
		}
	}

	for (const systemBin of [
		'/usr/bin/chromium',
		'/usr/bin/chromium-browser',
		'/usr/bin/google-chrome',
		'/usr/bin/google-chrome-stable',
	]) {
		if (fs.existsSync(systemBin)) {
			return systemBin;
		}
	}

	return undefined;
}

const executablePath = resolveChromiumExecutable();

export default defineConfig({
	testDir: './e2e',
	testMatch: '**/*.spec.ts',
	fullyParallel: false,
	workers: 1,
	retries: 0,
	timeout: 90_000,
	expect: {
		timeout: 15_000,
	},
	reporter: [['list']],
	use: {
		browserName: 'chromium',
		headless: true,
		viewport: { width: 1440, height: 900 },
		colorScheme: 'dark',
		actionTimeout: 15_000,
		navigationTimeout: 30_000,
		trace: 'off',
		screenshot: 'off',
		video: 'off',
		launchOptions: executablePath ? { executablePath } : undefined,
	},
});
