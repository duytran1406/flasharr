import { api } from './client';
import type { PluginInstanceDto } from './generated/PluginInstanceDto';
import type { HealthCheckDto } from './generated/HealthCheckDto';

export interface YouTubeItem {
  id: string;
  kind: string;
  title: string;
  channel_id: string;
  channel_name: string;
  description: string;
  duration_secs: number | null;
  view_count: number | null;
  is_short: boolean | null;
  is_live: boolean | null;
  published_at: string | null;
  thumbnails: string[];
}

export interface YouTubePlayback {
  video_id: string;
  embed_url: string;
}

const instancesPath = '/api/plugin-instances';
const instancePath = (id: string) => `${instancesPath}/${encodeURIComponent(id)}`;

export async function listYouTubeSources(): Promise<PluginInstanceDto[]> {
  const instances = await api.get<PluginInstanceDto[]>(instancesPath);
  return instances.filter((instance) => instance.plugin === 'youtube');
}

/** Empty replacement keeps the encrypted secret; no secret is ever read back. */
export function saveYouTubeSource(
  name: string,
  enabled: boolean,
  apiKey: string,
  instance?: PluginInstanceDto,
): Promise<PluginInstanceDto> {
  const trimmedName = name.trim();
  const key = apiKey.trim();
  if (!trimmedName) throw new Error('Enter a source name.');
  if (!instance && !key) throw new Error('Enter a YouTube Data API key.');
  const body = {
    name: trimmedName,
    enabled,
    settings: instance?.settings ?? {},
    secrets: key ? { api_key: key } : {},
  };
  return instance
    ? api.put<PluginInstanceDto>(instancePath(instance.id), body)
    : api.post<PluginInstanceDto>(instancesPath, { ...body, plugin: 'youtube' });
}

export function deleteYouTubeSource(id: string): Promise<void> {
  return api.del(instancePath(id));
}

export function testYouTubeSource(id: string): Promise<HealthCheckDto> {
  return api.post<HealthCheckDto>(`${instancePath(id)}/test`);
}

export function testYouTube(): Promise<{ ok: boolean }> {
  return api.post('/api/youtube/test');
}

export function searchYouTube(
  q: string,
  kind: 'video' | 'channel' | 'playlist' = 'video',
  limit = 20,
): Promise<YouTubeItem[]> {
  if (!q.trim()) throw new Error('Enter a search query.');
  if (!Number.isInteger(limit) || limit < 1 || limit > 50)
    throw new Error('Search limit must be between 1 and 50.');
  return api.get('/api/youtube/search', { query: { q: q.trim(), kind, limit } });
}

function videoId(id: string): string {
  if (!/^[A-Za-z0-9_-]{11}$/.test(id)) throw new Error('Invalid YouTube video ID.');
  return id;
}

export function getYouTubeVideo(id: string): Promise<YouTubeItem> {
  return api.get(`/api/youtube/video/${videoId(id)}`);
}

export function getYouTubeTranscript(
  id: string,
): Promise<{ video_id: string; transcript: string }> {
  return api.get(`/api/youtube/transcript/${videoId(id)}`);
}
