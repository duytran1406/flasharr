import { describe, expect, it } from 'vitest';
import { magnetDisplayName, parseMagnet, validateTorrentFile } from './addTorrent';

const VALID = 'magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567&dn=Ubuntu.iso';

describe('parseMagnet', () => {
	it('accepts a valid magnet with 40-char btih', () => {
		expect(parseMagnet(VALID)).toEqual({ ok: true, uri: VALID });
	});

	it('accepts a 32-char btih', () => {
		const m = 'magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef';
		expect(parseMagnet(`  ${m}  `)).toEqual({ ok: true, uri: m });
	});

	it('rejects empty input', () => {
		expect(parseMagnet('')).toEqual({ ok: false, problem: 'empty' });
		expect(parseMagnet('   ')).toEqual({ ok: false, problem: 'empty' });
	});

	it('rejects non-magnet strings', () => {
		expect(parseMagnet('https://example.com/foo.torrent')).toEqual({
			ok: false,
			problem: 'invalid'
		});
	});

	it('rejects magnet without btih', () => {
		expect(parseMagnet('magnet:?dn=foo')).toEqual({ ok: false, problem: 'invalid' });
	});

	it('rejects magnet with short btih', () => {
		expect(parseMagnet('magnet:?xt=urn:btih:abc')).toEqual({ ok: false, problem: 'invalid' });
	});
});

describe('magnetDisplayName', () => {
	it('extracts dn parameter', () => {
		expect(magnetDisplayName(VALID)).toBe('Ubuntu.iso');
	});

	it('returns null when absent', () => {
		expect(magnetDisplayName('magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef')).toBeNull();
	});
});

describe('validateTorrentFile', () => {
	const fakeFile = (name: string, size: number) => ({ name, size }) as File;

	it('accepts a small .torrent file', () => {
		expect(validateTorrentFile(fakeFile('ubuntu.torrent', 1024))).toEqual({ ok: true });
	});

	it('rejects a file larger than 10 MiB', () => {
		const result = validateTorrentFile(fakeFile('big.torrent', 11 * 1024 * 1024));
		expect(result).toEqual({ ok: false, problem: 'too_large' });
	});

	it('rejects a non-torrent file', () => {
		expect(validateTorrentFile(fakeFile('movie.mkv', 1024))).toEqual({
			ok: false,
			problem: 'wrong_type'
		});
	});
});
