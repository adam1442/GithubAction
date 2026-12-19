// Stage 05 pure checks: OSC parsers, unified diff, word diff, graph layout, fake git consistency. Run: npx tsx scripts/check05.ts
import assert from 'node:assert/strict';
import { unifiedDiff } from '../src/backend/mock/fakeDiff';
import { gitCommit, gitDiff, gitLog, gitStage, gitStatus, gitUnstage, REPO_ROOT } from '../src/backend/mock/fakeGit';
import { parseOsc133 } from '../src/terminal/shellIntegration';
import { parseOsc7, parseOsc99 } from '../src/terminal/cwd';
import { buildRows, parseDiff, wordDiff } from '../src/ui/git/diffModel';
import { layoutGraph } from '../src/ui/git/graph';

const ok = (name: string) => process.stdout.write(`  ok  ${name}\n`);

assert.equal(parseOsc7('file://PC/C:/Users/me/My%20Dir')?.path, 'C:\\Users\\me\\My Dir');
assert.equal(parseOsc7('file://host/home/me/%D8%A7%D8%B3%D9%86%D8%A7%D8%AF')?.path, '/home/me/اسناد');
assert.equal(parseOsc7('nonsense'), null);
assert.equal(parseOsc99('9;"C:\\Users\\me\\a b"')?.path, 'C:\\Users\\me\\a b');
assert.equal(parseOsc99('4;1;50'), null);
assert.deepEqual(parseOsc133('D;130'), { kind: 'D', code: 130 });
assert.deepEqual(parseOsc133('D'), { kind: 'D', code: null });
assert.equal(parseOsc133('Z'), null);
ok('OSC 7 / 9;9 / 133 parsers');

const a = 'one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n';
const b = 'one\ntwo\nthree\nFOUR\nfive\nsix\nseven\neight\nnine\nten\neleven\n';
const d = unifiedDiff('x.txt', a, b);
assert.match(d, /^@@ -1,7 \+1,7 @@|@@ -1,7 \+1,7 @@/m);
const parsed = parseDiff(d);
assert.equal(parsed[0].adds, 2);
assert.equal(parsed[0].dels, 1);
assert.equal(unifiedDiff('x', a, a), '');
assert.match(unifiedDiff('n', null, 'a\n'), /new file mode[\s\S]*@@ -0,0 \+1 @@/);
ok('unified diff generator + parser');

const w = wordDiff('const answer = 41;', 'const answer = 42;');
assert.ok(w && w.a.length === 1 && w.b.length === 1);
assert.equal(wordDiff('abc', 'xyz'), null);
ok('word diff');

const rows = buildRows(parseDiff(unifiedDiff('big.txt', Array.from({ length: 60 }, (_, i) => `l${i}`).join('\n') + '\n', Array.from({ length: 60 }, (_, i) => (i === 0 || i === 59 ? 'X' : `l${i}`)).join('\n') + '\n', 99)), false, new Set(), false);
assert.ok(rows.some((r) => r.k === 'fold'));
ok('long unchanged runs fold');

const g = layoutGraph([{ hash: 'c', parents: ['b', 'x'] }, { hash: 'x', parents: ['a'] }, { hash: 'b', parents: ['a'] }, { hash: 'a', parents: [] }]);
assert.equal(g.rows[0].outs.length, 2);
assert.equal(g.rows[2].outs[0].col, 1); // b joins the lane that already waits for a
ok('graph lanes (merge + converge)');

const before = gitStatus(REPO_ROOT)!;
assert.equal(before.operation, 'merge');
gitStage(['src/app/commands.ts', 'notes/ideas.md']);
assert.equal(gitStatus(REPO_ROOT)!.conflicted.length, 0);
assert.ok(gitStatus(REPO_ROOT)!.staged.some((f) => f.path === 'notes/ideas.md'));
gitUnstage(['notes/ideas.md']);
assert.ok(gitStatus(REPO_ROOT)!.untracked.some((f) => f.path === 'notes/ideas.md'));
assert.ok(gitDiff('src/ui/Titlebar.tsx').includes('data-tauri-drag-region'));
assert.equal(gitDiff('src/ui/Titlebar.tsx', true), '');
const { hash } = gitCommit('test merge');
assert.equal(gitStatus(REPO_ROOT)!.operation, undefined);
assert.equal(gitLog(1)[0].short, hash);
assert.equal(gitLog(1)[0].parents.length, 2);
assert.equal(gitStatus(REPO_ROOT, { limit: 2 })!.truncated! > 0, true);
assert.equal(gitStatus(REPO_ROOT, { untracked: 'no' })!.untracked.length, 0);
assert.throws(() => gitCommit('again'), /nothing to commit/);
ok('fake git: stage / unstage / merge commit / caps');
