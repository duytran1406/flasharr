/**
 * Pure validation for the add-torrent dialog (spec section 9).
 *
 * - `parseMagnet` validates a magnet URI has the `btih` hash.
 * - `MAX_FILE_SIZE` is the server's 10 MiB upload cap.
 */

const MAGNET_RE = /^magnet:\?xt=urn:btih:[a-zA-Z0-9]{32,}/;

export const MAX_FILE_SIZE = 10 * 1024 * 1024;

export interface MagnetResult {
	ok: true;
	uri: string;
}

export interface MagnetError {
	ok: false;
	problem: 'empty' | 'invalid';
}

export type MagnetValidation = MagnetResult | MagnetError;

export function parseMagnet(input: string): MagnetValidation {
	const trimmed = input.trim();
	if (!trimmed) return { ok: false, problem: 'empty' };
	if (!MAGNET_RE.test(trimmed)) return { ok: false, problem: 'invalid' };
	return { ok: true, uri: trimmed };
}

export interface FileValidation {
	ok: boolean;
	problem?: 'too_large' | 'wrong_type';
}

export function validateTorrentFile(file: File): FileValidation {
	if (file.size > MAX_FILE_SIZE) return { ok: false, problem: 'too_large' };
	const name = file.name.toLowerCase();
	if (!name.endsWith('.torrent')) return { ok: false, problem: 'wrong_type' };
	return { ok: true };
}

/** Extract the display name from a magnet URI (`&dn=...`), or null. */
export function magnetDisplayName(uri: string): string | null {
	const match = /[?&]dn=([^&]+)/.exec(uri);
	return match ? decodeURIComponent(match[1]) : null;
}
