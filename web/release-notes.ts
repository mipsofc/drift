import { version as installedVersion } from '../src-tauri/tauri.conf.json';
import releaseMarkdown from '../RELEASE_NOTES.md?raw';

export type ReleaseNotes = {
  version: string;
  preview?: boolean;
  highlights: { title?: string; text: string }[];
};

const versionKey = 'drift-last-release-version';

export const previewRelease: ReleaseNotes = {
  version: '0.1.15',
  preview: true,
  highlights: [
    { title: 'A quieter new tab', text: 'Give your wallpaper more room and keep your favourite sites close at hand.' },
    { title: 'Smoother media controls', text: 'See the current cover art in Glyph and adjust the volume as you browse.' },
    { title: 'Faster tab switching', text: 'Move between your open pages and pick up where you left off.' },
  ],
};

export function notesForLaunch(storage: Storage, alreadySetUp: boolean): ReleaseNotes | null {
  const lastVersion = storage.getItem(versionKey);
  if (lastVersion === installedVersion) return null;
  if (lastVersion) {
    const previous = lastVersion.split('.').map(Number);
    const version = installedVersion.split('.').map(Number);
    const changed = version.findIndex((part, index) => part !== previous[index]);
    if (changed < 0 || version[changed] < previous[changed]) return null;
  }
  storage.setItem(versionKey, installedVersion);
  if (!lastVersion && !alreadySetUp) return null;

  const [latest] = releaseMarkdown.trim().split(/\r?\n(?=# Drift )/);
  const [heading, ...lines] = latest.split(/\r?\n/);
  const highlights = heading.trim() === `# Drift ${installedVersion}`
    ? lines.flatMap(line => line.startsWith('- ') ? [{ text: line.slice(2).trim() }] : [])
    : [];
  return { version: installedVersion, highlights };
}
