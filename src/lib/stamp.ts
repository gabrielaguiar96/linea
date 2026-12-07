// A value tagged with what it was loaded for (a cover URL, the cover a tint was read from): it is
// shown only while that is still current, so a late or stale load never pairs with another track.

export type Stamp<T> = { key: string; value: T } | null;

export function stamped<T>(stamp: Stamp<T>, key: string | null | undefined): T | null {
  return stamp !== null && key !== null && key !== undefined && stamp.key === key ? stamp.value : null;
}
