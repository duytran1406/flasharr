import { describe, expect, it } from 'vitest';
import {
  MAX_TORRENT_FILE_BYTES,
  arrayBufferToBase64,
  buildLibraryMetadata,
  classifyIntakeLine,
  createClientBatchId,
  formatTorrentSize,
  getSingleFshareFolderUrl,
  parseIntakeLines,
  summarizeIntakeChips,
  uint8ToBase64,
  validateTorrentFile,
} from './addDownloadHelpers';

describe('addDownloadHelpers', () => {
  describe('classifyIntakeLine & parseIntakeLines', () => {
    it('auto-normalizes bare 40-char hex and 32-char base32 InfoHashes to canonical magnet URIs', () => {
      const hex = '6162636465666768696A6B6C6D6E6F7071727374';
      const parsedHex = classifyIntakeLine(hex);
      expect(parsedHex.kind).toBe('info_hash');
      expect(parsedHex.normalizedUrl).toBe(
        'magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374',
      );

      const b32 = 'mfrggzdfmztwq2lknnwg23tpobyxe43u';
      const parsedB32 = classifyIntakeLine(b32);
      expect(parsedB32.kind).toBe('info_hash');
      expect(parsedB32.normalizedUrl).toBe('magnet:?xt=urn:btih:MFRGGZDFMZTWQ2LKNNWG23TPOBYXE43U');
    });

    it('accepts case-insensitive magnet URIs and rejects magnets without a valid BTIH/BTMH hash', () => {
      const upper = 'MAGNET:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374&dn=Ubuntu+24.04';
      const valid = classifyIntakeLine(upper);
      expect(valid.kind).toBe('magnet');
      expect(valid.normalizedUrl).toBe(
        'magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374&dn=Ubuntu+24.04',
      );

      const broken = classifyIntakeLine('magnet:?dn=NoHashHere');
      expect(broken.kind).toBe('invalid');
      expect(broken.error).toContain('missing a valid info hash');
    });

    it('detects .torrent URLs, Fshare files/folders, TorBox links, and Direct HTTP links', () => {
      expect(
        classifyIntakeLine('https://releases.ubuntu.com/24.04/ubuntu.TORRENT?dl=1#top').kind,
      ).toBe('torrent_url');
      expect(classifyIntakeLine('https://www.fshare.vn/file/ABCDEF123456').kind).toBe(
        'fshare_file',
      );
      expect(classifyIntakeLine('https://www.fshare.vn/folder/FOLDER999?token=xyz').kind).toBe(
        'fshare_folder',
      );
      expect(classifyIntakeLine('https://dl.torbox.app/dl/12345/video.mkv').kind).toBe('torbox');
      expect(classifyIntakeLine('https://cdn.example.com/media/movie.mkv').kind).toBe(
        'direct_http',
      );
    });

    it('flags unsupported URI schemes and garbage lines as invalid', () => {
      const ftp = classifyIntakeLine('ftp://files.example.com/movie.mkv');
      expect(ftp.kind).toBe('invalid');
      expect(ftp.error).toContain('only magnet:, http://, and https:// links are supported');

      const plain = classifyIntakeLine('not a link at all');
      expect(plain.kind).toBe('invalid');
    });

    it('parses multi-line mixed batches, skips comments/blanks, deduplicates, and summarizes chips', () => {
      const text = [
        '# Mixed download batch',
        '',
        'magnet:?xt=urn:btih:6162636465666768696a6b6c6d6e6f7071727374&dn=One',
        '6162636465666768696a6b6c6d6e6f7071727375',
        '6162636465666768696A6B6C6D6E6F7071727375', // duplicate bare hash (case-insensitive)
        'https://tracker.example/get/release.torrent?passkey=abc',
        'https://www.fshare.vn/file/F1',
        'https://www.fshare.vn/file/F2',
        'https://cdn.example.com/archive.mkv',
      ].join('\n');

      const items = parseIntakeLines(text);
      expect(items).toHaveLength(6);

      const chips = summarizeIntakeChips(items);
      expect(chips.map((c) => c.label)).toEqual([
        '2 Magnets · BTIH',
        '1 .torrent URL',
        '2 Fshare VIP',
        '1 Direct HTTP',
      ]);
      expect(getSingleFshareFolderUrl(items)).toBeNull();
    });

    it('detects when a single Fshare folder URL is pasted for 1-click Browse Folder Files', () => {
      const singleFolder = parseIntakeLines('  https://www.fshare.vn/folder/COMM12345  \n');
      expect(getSingleFshareFolderUrl(singleFolder)).toBe('https://www.fshare.vn/folder/COMM12345');
    });
  });

  describe('.torrent file validation & base64 encoding', () => {
    it('validates .torrent extension, non-empty size, and 4 MiB ceiling', () => {
      expect(validateTorrentFile({ name: 'Ubuntu-24.04.torrent', size: 42_000 })).toBeNull();
      expect(
        validateTorrentFile({ name: 'UPPER.TORRENT', size: MAX_TORRENT_FILE_BYTES }),
      ).toBeNull();
      expect(validateTorrentFile({ name: 'movie.mkv', size: 1024 })).toContain(
        'not a .torrent file',
      );
      expect(validateTorrentFile({ name: 'empty.torrent', size: 0 })).toContain('empty');
      expect(
        validateTorrentFile({ name: 'huge.torrent', size: MAX_TORRENT_FILE_BYTES + 1 }),
      ).toContain('exceeds the 4 MiB limit');
    });

    it('encodes arbitrary binary Uint8Array and ArrayBuffer payloads to exact RFC-4648 base64', () => {
      const sample = new TextEncoder().encode('d4:infod6:lengthi123e4:name4:testee');
      expect(uint8ToBase64(sample)).toBe('ZDQ6aW5mb2Q2Omxlbmd0aGkxMjNlNDpuYW1lNDp0ZXN0ZWU=');
      expect(arrayBufferToBase64(sample.buffer)).toBe(
        'ZDQ6aW5mb2Q2Omxlbmd0aGkxMjNlNDpuYW1lNDp0ZXN0ZWU=',
      );
      // Padding cases: 1, 2, and 3 bytes
      expect(uint8ToBase64(new Uint8Array([0x66]))).toBe('Zg==');
      expect(uint8ToBase64(new Uint8Array([0x66, 0x6f]))).toBe('Zm8=');
      expect(uint8ToBase64(new Uint8Array([0x66, 0x6f, 0x6f]))).toBe('Zm9v');
    });

    it('formats byte sizes cleanly', () => {
      expect(formatTorrentSize(0)).toBe('0 B');
      expect(formatTorrentSize(512)).toBe('512 B');
      expect(formatTorrentSize(24_576)).toBe('24.0 KB');
      expect(formatTorrentSize(2 * 1024 * 1024)).toBe('2.00 MB');
    });
  });

  describe('buildLibraryMetadata & createClientBatchId', () => {
    it('builds movie and TV season/episode metadata or returns validation errors', () => {
      expect(
        buildLibraryMetadata({
          enabled: false,
          mediaType: 'movie',
          title: 'Ignored',
          year: '',
          season: '',
          episode: '',
        }),
      ).toEqual({});

      expect(
        buildLibraryMetadata({
          enabled: true,
          mediaType: 'movie',
          title: '  Dune: Part Two ',
          year: '2024',
          season: '',
          episode: '',
        }),
      ).toEqual({
        tmdb: {
          media_type: 'movie',
          title: 'Dune: Part Two',
          year: 2024,
        },
      });

      expect(
        buildLibraryMetadata({
          enabled: true,
          mediaType: 'tv',
          title: 'Severance',
          year: '2022',
          season: '2',
          episode: '1',
        }),
      ).toEqual({
        tmdb: {
          media_type: 'tv',
          title: 'Severance',
          year: 2022,
          season: 2,
          episode: 1,
        },
      });

      const missingSeason = buildLibraryMetadata({
        enabled: true,
        mediaType: 'tv',
        title: 'Severance',
        year: '',
        season: '',
        episode: '3',
      });
      expect(missingSeason.error).toContain('Season');
    });

    it('generates bounded client batch IDs', () => {
      const id = createClientBatchId();
      expect(id.startsWith('batch-')).toBe(true);
      expect(id.length).toBeLessThanOrEqual(64);
    });
  });
});
