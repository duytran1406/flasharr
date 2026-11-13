import { describe, expect, it } from 'vitest';

import { featureForPath } from './features';

describe('featureForPath', () => {
  it('maps every page to the feature it needs', () => {
    expect(featureForPath('/')?.feature).toBe('discovery');
    expect(featureForPath('/settings')?.feature).toBe('settings');
    expect(featureForPath('/downloads')?.feature).toBe('acquisitions'); // the capability the server lists (M2-8)
    expect(featureForPath('/torrents')?.feature).toBe('torrents');
    expect(featureForPath('/discover')?.feature).toBe('discovery');
    expect(featureForPath('/movie/27205')?.feature).toBe('discovery');
    expect(featureForPath('/tv/1396')?.feature).toBe('discovery');
    expect(featureForPath('/collection/10')?.feature).toBe('discovery');
    expect(featureForPath('/library')?.feature).toBe('library');
    expect(featureForPath('/library/series/5')?.feature).toBe('library');
    expect(featureForPath('/calendar')?.feature).toBe('library');
  });

  it('needs nothing for setup and does not match by prefix alone', () => {
    expect(featureForPath('/setup')).toBeNull();
    expect(featureForPath('/settingsx')).toBeNull();
  });
});
