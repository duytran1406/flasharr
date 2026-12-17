import fs from 'node:fs';
import path from 'node:path';

export interface SeededMediaDirectories {
	root: string;
	data: string;
	downloads: string;
	movies: string;
	tv: string;
	inceptionMkv: string;
	severanceMkv: string;
	severanceViSrt: string;
}

function ebmlVint(len: number): Buffer {
	if (len < 0x7f) {
		return Buffer.from([0x80 | len]);
	}
	if (len < 0x3fff) {
		return Buffer.from([0x40 | ((len >> 8) & 0x3f), len & 0xff]);
	}
	return Buffer.from([
		0x20 | ((len >> 16) & 0x1f),
		(len >> 8) & 0xff,
		len & 0xff,
	]);
}

function ebmlElement(id: readonly number[], payload: Buffer): Buffer {
	return Buffer.concat([Buffer.from(id), ebmlVint(payload.length), payload]);
}

function ebmlUint(id: readonly number[], value: number): Buffer {
	let bytes: number[];
	if (value <= 0xff) {
		bytes = [value];
	} else if (value <= 0xffff) {
		bytes = [(value >> 8) & 0xff, value & 0xff];
	} else {
		bytes = [
			(value >>> 24) & 0xff,
			(value >>> 16) & 0xff,
			(value >>> 8) & 0xff,
			value & 0xff,
		];
	}
	return ebmlElement(id, Buffer.from(bytes));
}

function ebmlAscii(id: readonly number[], text: string): Buffer {
	return ebmlElement(id, Buffer.from(text, 'utf8'));
}

/**
 * Builds a valid Matroska EBML (`.mkv`) binary header & track table parsed by
 * Flasharr's pure-Rust `MediaProbe` (`3840x2160` HEVC + HDR10 + EAC3 5.1 EN +
 * embedded `eng` UTF-8 subtitle stream).
 */
export function buildSynthetic4kHevcEngMkv(
	width = 3840,
	height = 2160,
): Buffer {
	const headerBody = Buffer.concat([
		ebmlUint([0x42, 0x86], 1),
		ebmlAscii([0x42, 0x82], 'matroska'),
	]);
	const ebmlHeader = ebmlElement([0x1a, 0x45, 0xdf, 0xa3], headerBody);

	const colour = ebmlUint([0x55, 0xba], 16); // PQ / HDR10 transfer characteristics
	const videoMeta = Buffer.concat([
		ebmlUint([0xb0], width),
		ebmlUint([0xba], height),
		ebmlElement([0x55, 0xb0], colour),
	]);
	const videoTrack = ebmlElement(
		[0xae],
		Buffer.concat([
			ebmlUint([0x83], 1), // TrackType = Video
			ebmlAscii([0x86], 'V_MPEGH/ISO/HEVC'),
			ebmlElement([0xe0], videoMeta),
		]),
	);

	const audioMeta = ebmlUint([0x9f], 6); // 5.1 channels
	const audioTrack = ebmlElement(
		[0xae],
		Buffer.concat([
			ebmlUint([0x83], 2), // TrackType = Audio
			ebmlAscii([0x86], 'A_EAC3'),
			ebmlAscii([0x22, 0xb5, 0x9c], 'eng'),
			ebmlElement([0xe1], audioMeta),
		]),
	);

	const engSubTrack = ebmlElement(
		[0xae],
		Buffer.concat([
			ebmlUint([0x83], 17), // TrackType = Subtitle
			ebmlAscii([0x86], 'S_TEXT/UTF8'),
			ebmlAscii([0x22, 0xb5, 0x9c], 'eng'),
		]),
	);

	const tracks = ebmlElement(
		[0x16, 0x54, 0xae, 0x6b],
		Buffer.concat([videoTrack, audioTrack, engSubTrack]),
	);
	const cluster = ebmlElement(
		[0x1f, 0x43, 0xb6, 0x75],
		Buffer.alloc(256, 0xaa),
	);
	const segment = ebmlElement(
		[0x18, 0x53, 0x80, 0x67],
		Buffer.concat([tracks, cluster]),
	);

	return Buffer.concat([ebmlHeader, segment]);
}

export function seedSyntheticMediaDirectories(
	tempRoot: string,
): SeededMediaDirectories {
	const data = path.join(tempRoot, 'data');
	const downloads = path.join(tempRoot, 'downloads');
	const movies = path.join(tempRoot, 'movies');
	const tv = path.join(tempRoot, 'tv');

	for (const dir of [data, downloads, movies, tv]) {
		fs.mkdirSync(dir, { recursive: true });
	}

	const mkvBytes = buildSynthetic4kHevcEngMkv(3840, 2160);

	const inceptionDir = path.join(movies, 'Inception (2010)');
	fs.mkdirSync(inceptionDir, { recursive: true });
	const inceptionMkv = path.join(inceptionDir, 'Inception (2010).mkv');
	fs.writeFileSync(inceptionMkv, mkvBytes);

	const severanceSeasonDir = path.join(tv, 'Severance (2022)', 'Season 01');
	fs.mkdirSync(severanceSeasonDir, { recursive: true });
	const severanceMkv = path.join(
		severanceSeasonDir,
		'Severance (2022) - S01E01-E02.mkv',
	);
	const severanceViSrt = path.join(
		severanceSeasonDir,
		'Severance (2022) - S01E01-E02.vi.srt',
	);
	fs.writeFileSync(severanceMkv, mkvBytes);
	fs.writeFileSync(
		severanceViSrt,
		[
			'1',
			'00:00:01,000 --> 00:00:04,000',
			'Chào mừng đến tầng Tách Biệt của Lumon Industries.',
			'',
		].join('\n'),
		'utf8',
	);

	return {
		root: tempRoot,
		data,
		downloads,
		movies,
		tv,
		inceptionMkv,
		severanceMkv,
		severanceViSrt,
	};
}
