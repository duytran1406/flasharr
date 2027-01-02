/** Main's card vocabulary, backed by independent library and transfer facts. */
export interface CardLibraryState {
  tvdbId?: number | null;
  monitored?: boolean;
  hasFile?: boolean;
  status?: string | null;
  episodeCount?: number | null;
  episodeFileCount?: number | null;
  coverageEpisodeCount?: number | null;
  coverageFileCount?: number | null;
  releaseDate?: string | null;
}

export interface CardIdentity {
  kind: 'movie' | 'series';
  tmdbId?: number | null;
  tvdbId?: number | null;
}

const tones = {
  cyan: 'var(--cui-primary)',
  green: 'var(--cui-success)',
  red: 'var(--cui-danger)',
  yellow: 'var(--cui-warning)',
  blue: 'var(--cui-info)',
  purple: 'var(--cui-accent)',
  gray: 'var(--cui-text-tertiary)',
};

function count(value: number | null | undefined): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null;
}

/** Older servers expose catalog totals only; never call that denominator aired coverage. */
export function cardCoverage(library: CardLibraryState | null | undefined) {
  const verified =
    count(library?.coverageEpisodeCount) !== null && count(library?.coverageFileCount) !== null;
  const total = count(verified ? library?.coverageEpisodeCount : library?.episodeCount);
  const owned = count(verified ? library?.coverageFileCount : library?.episodeFileCount);
  const progress =
    total !== null && total > 0 && owned !== null
      ? Math.min(owned < total ? 99 : 100, Math.round((owned / total) * 100))
      : 0;
  return { total, owned, progress, verified };
}

export function mediaCardStatus(input: {
  kind: CardIdentity['kind'];
  library?: CardLibraryState | null;
  transfer?: string | null;
  releaseDate?: string | null;
  now?: number;
}) {
  const { kind, library, transfer } = input;
  const coverage = cardCoverage(library);
  const result = (tone: keyof typeof tones, label: string) => ({
    ...coverage,
    color: tones[tone],
    label,
  });
  const transferLabels: Record<string, string> = {
    QUEUED: 'Queued',
    RESOLVING: 'Resolving',
    STARTING: 'Resolving',
    DOWNLOADING: 'Downloading',
    PLACING: 'Placing',
    EXTRACTING: 'Placing',
    IMPORTING: 'Importing',
    PAUSED: 'Paused',
    WAITING: 'Waiting',
  };
  const phase = transfer?.toUpperCase();
  if (phase && transferLabels[phase]) {
    return result(
      phase === 'PAUSED' || phase === 'WAITING' ? 'yellow' : 'purple',
      transferLabels[phase],
    );
  }
  if (phase === 'FAILED') return result('red', 'Download failed');
  if (library === undefined) return result('gray', 'Library status unavailable');
  if (library === null) return result('gray', 'Not in library');
  const monitoring = library.monitored === true ? 'monitored' : 'unmonitored';
  const status = (library.status ?? '').toLowerCase();
  if (kind === 'movie') {
    if (library.hasFile === true) return result('green', `Downloaded · ${monitoring}`);
    const release = Date.parse(input.releaseDate || library.releaseDate || '');
    if (Number.isFinite(release) && release > (input.now ?? Date.now())) {
      return result('blue', `${library.monitored ? 'Monitored' : 'Unmonitored'} · unreleased`);
    }
    if (library.hasFile === undefined) return result('gray', `In library · ${monitoring}`);
    return result(library.monitored ? 'red' : 'yellow', `Missing · ${monitoring}`);
  }
  const { owned, total } = coverage;
  if (total !== null && owned !== null && total > 0) {
    if (owned < total)
      return result(
        library.monitored ? 'red' : 'yellow',
        `${library.monitored ? 'Monitored' : 'Unmonitored'} · incomplete`,
      );
    if (!coverage.verified) return result('yellow', `Catalog covered · ${monitoring}`);
    if (status.includes('continuing'))
      return result(
        'cyan',
        `Continuing · fully caught up${library.monitored ? '' : ' · unmonitored'}`,
      );
    if (status.includes('ended'))
      return result('green', `Ended · complete${library.monitored ? '' : ' · unmonitored'}`);
    return result('green', `Complete · ${monitoring}`);
  }
  if (status.includes('upcoming')) return result('blue', `Upcoming · ${monitoring}`);
  if (total === 0 && coverage.verified)
    return result('blue', `No released episodes · ${monitoring}`);
  if (status.includes('ended')) return result('yellow', `Ended · coverage unknown · ${monitoring}`);
  if (status.includes('continuing'))
    return result('yellow', `Continuing · coverage unknown · ${monitoring}`);
  return result('gray', `In library · ${monitoring}`);
}

interface CardTask {
  state: string;
  created_at?: string | null;
  tmdb_id?: number | null;
  tvdb_id?: number | null;
  media_kind?: string | null;
}

function externalId(value: number | null | undefined): value is number {
  return (
    typeof value === 'number' &&
    Number.isSafeInteger(value) &&
    value > 0 &&
    !(value >= 1_900_000_000 && value < 2_100_000_000)
  );
}

const transferPriority = [
  'IMPORTING',
  'EXTRACTING',
  'PLACING',
  'DOWNLOADING',
  'STARTING',
  'RESOLVING',
  'QUEUED',
  'WAITING',
  'PAUSED',
];

/** One index per store update, never a subscription or a request per poster. */
export function indexCardTransfers(tasks: Iterable<CardTask>): Map<string, string> {
  const candidates = new Map<string, { state: string; created: number }>();
  function add(key: string, state: string, created: number) {
    const previous = candidates.get(key);
    const priority = transferPriority.indexOf(state);
    const previousPriority = previous ? transferPriority.indexOf(previous.state) : -1;
    // Live work wins. Terminal history follows attempt creation, not iteration order.
    const replace =
      !previous ||
      (priority >= 0
        ? previousPriority < 0 || priority < previousPriority
        : previousPriority < 0 &&
          (Number.isFinite(created) &&
          Number.isFinite(previous.created) &&
          created !== previous.created
            ? created > previous.created
            : state === 'COMPLETED'));
    if (replace) candidates.set(key, { state, created });
  }
  for (const task of tasks) {
    const state = task.state.toUpperCase();
    if (!transferPriority.includes(state) && state !== 'FAILED' && state !== 'COMPLETED') continue;
    const created = Date.parse(task.created_at ?? '');
    const kind = task.media_kind;
    if (kind === 'movie' && externalId(task.tmdb_id))
      add(`movie:tmdb:${task.tmdb_id}`, state, created);
    if (kind !== 'series') continue;
    if (externalId(task.tvdb_id)) add(`series:tvdb:${task.tvdb_id}`, state, created);
    if (externalId(task.tmdb_id)) {
      add(`series:tmdb:${task.tmdb_id}`, state, created);
      if (!externalId(task.tvdb_id)) add(`series:bridge:${task.tmdb_id}`, state, created);
    }
  }
  return new Map(
    [...candidates]
      .filter(([, task]) => task.state !== 'COMPLETED')
      .map(([key, task]) => [key, task.state]),
  );
}

export function cardTransfer(
  index: ReadonlyMap<string, string>,
  identity: CardIdentity,
): string | null {
  if (identity.kind === 'movie')
    return externalId(identity.tmdbId)
      ? (index.get(`movie:tmdb:${identity.tmdbId}`) ?? null)
      : null;
  if (externalId(identity.tvdbId)) {
    return (
      index.get(`series:tvdb:${identity.tvdbId}`) ??
      (externalId(identity.tmdbId) ? index.get(`series:bridge:${identity.tmdbId}`) : undefined) ??
      null
    );
  }
  return externalId(identity.tmdbId) ? (index.get(`series:tmdb:${identity.tmdbId}`) ?? null) : null;
}

export type EpisodeStatusTone = 'success' | 'danger' | 'accent' | 'warning' | 'info' | 'neutral';

export interface EpisodeTransferTask extends CardTask {
  tmdb_season?: number | null;
  tmdb_episode?: number | null;
}

export function indexEpisodeTransfers(
  tasks: Iterable<EpisodeTransferTask>,
  identity: { tmdbId?: number | null; tvdbId?: number | null },
): Map<string, string> {
  const candidates = new Map<string, { state: string; created: number }>();
  const targetTvdb = externalId(identity.tvdbId) ? identity.tvdbId : null;
  const targetTmdb = externalId(identity.tmdbId) ? identity.tmdbId : null;
  if (targetTvdb === null && targetTmdb === null) return new Map();

  function add(key: string, state: string, created: number) {
    const previous = candidates.get(key);
    const priority = transferPriority.indexOf(state);
    const previousPriority = previous ? transferPriority.indexOf(previous.state) : -1;
    const replace =
      !previous ||
      (priority >= 0
        ? previousPriority < 0 || priority < previousPriority
        : previousPriority < 0 &&
          (Number.isFinite(created) &&
          Number.isFinite(previous.created) &&
          created !== previous.created
            ? created > previous.created
            : state === 'COMPLETED'));
    if (replace) candidates.set(key, { state, created });
  }

  for (const task of tasks) {
    if (task.media_kind !== 'series') continue;
    const taskTvdb = externalId(task.tvdb_id) ? task.tvdb_id : null;
    const taskTmdb = externalId(task.tmdb_id) ? task.tmdb_id : null;
    const matchTvdb = targetTvdb !== null && taskTvdb === targetTvdb;
    const matchTmdb = targetTmdb !== null && taskTmdb === targetTmdb;
    if (!matchTvdb && !matchTmdb) continue;

    const state = task.state.toUpperCase();
    if (!transferPriority.includes(state) && state !== 'FAILED' && state !== 'COMPLETED') continue;
    const season = typeof task.tmdb_season === 'number' && task.tmdb_season >= 0 ? Math.trunc(task.tmdb_season) : null;
    const episode = typeof task.tmdb_episode === 'number' && task.tmdb_episode >= 0 ? Math.trunc(task.tmdb_episode) : null;
    if (season === null) continue;
    const created = Date.parse(task.created_at ?? '');
    if (episode !== null) {
      add(`S${season}E${episode}`, state, created);
    } else {
      add(`S${season}`, state, created);
    }
  }

  return new Map(
    [...candidates]
      .filter(([, task]) => task.state !== 'COMPLETED')
      .map(([key, task]) => [key, task.state]),
  );
}

export function episodeCardStatus(input: {
  hasFile: boolean;
  monitored: boolean;
  isUpcoming: boolean;
  transfer?: string | null;
}): { label: string; color: string; tone: EpisodeStatusTone } {
  const transferLabels: Record<string, string> = {
    QUEUED: 'Queued',
    RESOLVING: 'Resolving',
    STARTING: 'Resolving',
    DOWNLOADING: 'Downloading',
    PLACING: 'Placing',
    EXTRACTING: 'Placing',
    IMPORTING: 'Importing',
    PAUSED: 'Paused',
    WAITING: 'Waiting',
  };
  const phase = input.transfer?.toUpperCase();
  if (phase && transferLabels[phase]) {
    const isWait = phase === 'PAUSED' || phase === 'WAITING';
    return {
      label: transferLabels[phase],
      color: isWait ? tones.yellow : tones.purple,
      tone: isWait ? 'warning' : 'accent',
    };
  }
  if (phase === 'FAILED') {
    return { label: 'Failed', color: tones.red, tone: 'danger' };
  }
  if (input.hasFile) {
    return { label: 'Complete', color: tones.green, tone: 'success' };
  }
  if (input.isUpcoming) {
    return { label: 'Unaired', color: tones.blue, tone: 'info' };
  }
  if (input.monitored) {
    return { label: 'Missing', color: tones.red, tone: 'danger' };
  }
  return { label: 'Missing', color: tones.yellow, tone: 'warning' };
}
