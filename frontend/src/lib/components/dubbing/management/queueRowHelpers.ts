import {
  formatCredits,
  formatStageLabel,
  statusBadgeTone,
  type NormalizedQueueJob,
} from '../dubbingManagementHelpers';

export function pct(progress: number | null): number {
  if (progress == null || !Number.isFinite(progress)) return 0;
  return Math.round(Math.max(0, Math.min(1, progress)) * 100);
}

export function stageBarColor(status: string): string {
  const tone = statusBadgeTone(status);
  if (tone === 'success') return 'var(--cui-success)';
  if (tone === 'danger') return 'var(--cui-danger)';
  if (tone === 'warning') return 'var(--cui-warning)';
  if (tone === 'info') return 'var(--cui-info)';
  if (tone === 'neutral') return 'var(--cui-text-tertiary)';
  return 'var(--cui-primary)';
}

export function shortId(id: string): string {
  const clean = id.trim();
  if (!clean) return '—';
  return clean.length > 12 ? clean.slice(0, 10) : clean;
}

export function jobStatusSubline(job: NormalizedQueueJob): string | null {
  if (job.failedAtStep) {
    return `Failed at ${formatStageLabel(job.failedAtStep)}`;
  }
  if (job.resumableFromStep &&  ['failed', 'paused_action'].includes(job.statusGroup )) {
    return `Resume: ${formatStageLabel(job.resumableFromStep)}`;
  }
  if (job.checkpoints.length > 0 && job.statusGroup !== 'completed') {
    return `${job.checkpoints.length} ${job.checkpoints.length === 1 ? 'checkpoint' : 'checkpoints'}`;
  }
  if (job.dubCueCount != null && job.dubCueCount > 0) {
    if (job.unknownCount != null && job.unknownCount > 0) {
      return `${job.dubCueCount} cues · ${job.unknownCount} unk`;
    }
    return `${job.dubCueCount} cues`;
  }
  return null;
}

export function jobStageDetail(job: NormalizedQueueJob): string | null {
  if (job.message && job.message.trim()) return job.message.trim();
  if (job.gateTitle) return job.gateTitle;
  if (job.recheckHardBlockers.length > 0) return job.recheckHardBlockers[0];
  if (job.recheckReasons.length > 0) return job.recheckReasons[0];
  if (job.speakerCount != null && job.speakerCount > 0 && job.dubCueCount != null) {
    return `${job.dubCueCount} cues · ${job.speakerCount} speakers`;
  }
  if (job.statusGroup === 'completed') {
    return job.outputFormat === 'mkv'
      ? 'Remuxed MKV published'
      : job.outputFormat === 'mka'
        ? 'Sidecar MKA published'
        : 'All stages complete';
  }
  return null;
}

export function jobCreditsDisplay(job: NormalizedQueueJob): {
  primary: string;
  sub: string | null;
  title: string;
} {
  if (job.actualCredits != null) {
    const estPart = job.credits > 0 ? ` · Est: ${formatCredits(job.credits)}` : '';
    return {
      primary: formatCredits(job.actualCredits),
      sub: 'actual',
      title: `Actual credits spent: ${formatCredits(job.actualCredits)}${estPart}`,
    };
  }
  if (job.credits > 0) {
    return {
      primary: `~${formatCredits(job.credits)}`,
      sub: 'est.',
      title: `Estimated credits: ${formatCredits(job.credits)}`,
    };
  }
  return {
    primary: '0',
    sub: job.dubCueCount ? `${job.dubCueCount} cues` : null,
    title: 'No TTS credits recorded yet',
  };
}
