import assert from 'node:assert/strict';
import test from 'node:test';
import { highlightParts, localMatches, looksSensitive, mergeSuggestions, remoteAllowed } from './suggestions.mjs';

const pins = [
  { title: 'GitHub', url: 'https://github.com/' },
  { title: 'Git manual', url: 'https://git-scm.com/doc', icon: 'data:image/png;base64,x' },
];
const history = [
  { url: 'https://github.com/mipsofc/drift', title: 'mipsofc/drift', visitedAt: 3 },
  { url: 'https://example.com/git-tutorial', title: 'Git tutorial', visitedAt: 2 },
  { url: 'https://news.example.org/', title: 'Daily news', visitedAt: 1 },
];

test('local matches put shortcuts first and cap at three', () => {
  const items = localMatches('git', history, pins);
  assert.equal(items.length, 3);
  assert.deepEqual(items.map(i => i.url), [
    'https://github.com/',
    'https://git-scm.com/doc',
    'https://github.com/mipsofc/drift',
  ]);
  assert.equal(items[1].icon, 'data:image/png;base64,x');
});

test('local matches dedupe by canonical url and skip empty queries', () => {
  const dup = [...history, { url: 'https://github.com', title: 'GitHub', visitedAt: 0 }];
  const items = localMatches('github', dup, pins, 8);
  assert.equal(items.filter(i => i.text === 'GitHub').length, 1);
  assert.equal(new Set(items.map(i => i.url)).size, items.length);
  assert.deepEqual(localMatches('  ', history, pins), []);
});

test('local matches collapse www/slash/query variants of the same page', () => {
  const items = localMatches('youtube', [
    { url: 'https://www.youtube.com/?app=desktop', title: 'YouTube', visitedAt: 1 },
    { url: 'https://www.youtube.com/watch?v=abc', title: 'Some video', visitedAt: 0 },
  ], [{ title: 'YouTube', url: 'https://youtube.com' }], 8);
  assert.equal(items.length, 2);
  assert.equal(items[0].url, 'https://youtube.com');
});

test('merge keeps local first, drops duplicates and the typed text itself', () => {
  const items = mergeSuggestions('git', localMatches('git', history, pins), [
    'git',
    'GitHub',
    'git actions',
    'github',
    'git status',
    'git commit',
    'git push',
    'git pull',
    'git branch',
  ]);
  assert.equal(items[0].kind, 'local');
  assert.deepEqual(items.slice(3).map(i => i.text), ['git actions', 'git status', 'git commit', 'git push', 'git pull']);
  assert.equal(items.length, 8);
});

test('sensitive text is never sent remotely', () => {
  for (const t of [
    'https://example.com/path',
    'user:pass@example.com',
    'example.com',
    'localhost:3000/dev',
    'C:\\Users\\me\\secret.txt',
    '/home/me/notes',
    'me@example.com',
    'Tr7$kQ9!mZ2x',
  ]) assert.equal(looksSensitive(t), true, t);
  for (const t of ['git hub', 'how do i center a div', 'rust ownership', 'news']) {
    assert.equal(looksSensitive(t), false, t);
  }
});

test('remote requires the toggle on, a normal window and safe text', () => {
  assert.equal(remoteAllowed('git hub', true, false), true);
  assert.equal(remoteAllowed('git hub', false, false), false);
  assert.equal(remoteAllowed('git hub', true, true), false);
  assert.equal(remoteAllowed('example.com', true, false), false);
  assert.equal(remoteAllowed('  ', true, false), false);
});

test('highlight marks the typed part and leaves the rest different', () => {
  assert.deepEqual(highlightParts('github actions', 'git'), [
    { part: 'git', match: true },
    { part: 'hub actions', match: false },
  ]);
  assert.deepEqual(highlightParts('my git repo', 'GIT'), [
    { part: 'my ', match: false },
    { part: 'git', match: true },
    { part: ' repo', match: false },
  ]);
  assert.deepEqual(highlightParts('unrelated', 'git'), [{ part: 'unrelated', match: false }]);
});
