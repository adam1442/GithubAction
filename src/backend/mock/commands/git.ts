import { BOLD, bold, c, dim, palette } from '../ansi';
import { fakeFs } from '../fakeFs';
import {
  gitBranches, gitCheckout, gitCommit, gitDiff, gitLog, gitMergeAbort, gitMergeSource, gitOperation, gitPull, gitPush, gitShow,
  gitStage, gitStageTracked, gitStashCount, gitStatus, gitUnstage, repoRootFor, REPO_ROOT,
} from '../fakeGit';
import type { CmdCtx, CommandDef } from '../shellTypes';

const red = (s: string) => c(palette.red, s);
const green = (s: string) => c(palette.green, s);
const fail = (ctx: CmdCtx, msg: string): number => { ctx.print(c(palette.red, msg)); return 128; };
const rel = (ctx: CmdCtx, p: string): string => (p === '.' || p === '-A' ? '.' : fakeFs.resolve(ctx.cwd, p).replace(REPO_ROOT + '/', ''));

const LABEL: Record<string, string> = { modified: 'modified:   ', added: 'new file:   ', deleted: 'deleted:    ', renamed: 'renamed:    ', typechange: 'typechange: ', conflicted: 'both modified:   ' };

function colorDiff(text: string): string {
  return text.split('\n').map((l) => {
    if (l.startsWith('diff --git') || l.startsWith('index ') || l.startsWith('--- ') || l.startsWith('+++ ') || l.startsWith('new file') || l.startsWith('deleted file')) return bold(l);
    if (l.startsWith('@@')) return c(palette.cyan, l);
    if (l.startsWith('+')) return green(l);
    if (l.startsWith('-')) return red(l);
    return l;
  }).join('\n');
}

function status(ctx: CmdCtx, short: boolean): number {
  const s = gitStatus(ctx.cwd);
  if (!s) return fail(ctx, 'fatal: not a git repository (or any of the parent directories): .git');
  if (short) {
    ctx.print(`${c(palette.violet, '##')} ${s.branch ?? 'HEAD (no branch)'}${s.upstream ? `...${s.upstream}` : ''}${s.ahead || s.behind ? ` [${[s.ahead ? `ahead ${s.ahead}` : '', s.behind ? `behind ${s.behind}` : ''].filter(Boolean).join(', ')}]` : ''}`);
    for (const f of [...s.conflicted, ...s.staged, ...s.unstaged, ...s.untracked]) {
      if (f.kind === 'untracked') { ctx.print(`${red('??')} ${f.path}`); continue; }
      if (f.kind === 'conflicted') { ctx.print(`${red('UU')} ${f.path}`); continue; }
      const isStaged = s.staged.includes(f);
      ctx.print(`${isStaged ? green(f.index) + ' ' : ' ' + red(f.worktree)} ${f.path}`);
    }
    return 0;
  }
  ctx.print(s.branch ? `On branch ${bold(s.branch)}` : `HEAD detached at ${bold(s.head ?? '')}`);
  if (s.upstream && s.ahead && s.behind) ctx.print(`Your branch and '${s.upstream}' have diverged,\nand have ${s.ahead} and ${s.behind} different commits each, respectively.`);
  else if (s.upstream && s.ahead) ctx.print(`Your branch is ahead of '${s.upstream}' by ${s.ahead} commit${s.ahead > 1 ? 's' : ''}.\n  (use "git push" to publish your local commits)`);
  else if (s.upstream && s.behind) ctx.print(`Your branch is behind '${s.upstream}' by ${s.behind} commit${s.behind > 1 ? 's' : ''}, and can be fast-forwarded.\n  (use "git pull" to update your local branch)`);
  else if (s.upstream) ctx.print(`Your branch is up to date with '${s.upstream}'.`);
  if (s.operation === 'merge') ctx.print(s.conflicted.length ? `\nYou have unmerged paths.\n  ${dim('(fix conflicts and run "git commit")')}\n  ${dim('(use "git merge --abort" to abort the merge)')}` : `\nAll conflicts fixed but you are still merging.\n  ${dim('(use "git commit" to conclude merge)')}`);
  const section = (title: string, hint: string, list: typeof s.staged, color: (x: string) => string, labelled: boolean) => {
    if (!list.length) return;
    ctx.print(`\n${title}\n  ${dim(hint)}`);
    for (const f of list) ctx.print(`\t${color((labelled ? LABEL[f.kind] ?? '' : '') + f.path)}`);
  };
  section('Unmerged paths:', '(use "git add <file>..." to mark resolution)', s.conflicted, red, true);
  section('Changes to be committed:', '(use "git restore --staged <file>..." to unstage)', s.staged, green, true);
  section('Changes not staged for commit:', '(use "git add <file>..." to update what will be committed)', s.unstaged, red, true);
  section('Untracked files:', '(use "git add <file>..." to include in what will be committed)', s.untracked, red, false);
  if (!s.staged.length && !s.unstaged.length && !s.untracked.length && !s.conflicted.length) ctx.print('\nnothing to commit, working tree clean');
  else if (!s.staged.length && !s.conflicted.length) ctx.print('\nno changes added to commit (use "git add" and/or "git commit -a")');
  return 0;
}

function log(ctx: CmdCtx): number {
  const nIdx = ctx.args.findIndex((a) => a === '-n');
  const num = ctx.args.map((a) => /^-(\d+)$/.exec(a)?.[1]).find(Boolean);
  const oneline = ctx.args.includes('--oneline');
  const limit = Number(nIdx >= 0 ? ctx.args[nIdx + 1] : num ?? (oneline ? 12 : 4)) || 4;
  const graph = ctx.args.includes('--graph');
  for (const e of gitLog(limit, ctx.args.includes('--all'))) {
    const refs = e.refs.length ? ` ${c(palette.yellow, '(')}${e.refs.map((r) => (r.startsWith('HEAD') ? c(palette.cyan, r, BOLD) : r.startsWith('origin') ? red(r) : r.startsWith('tag') ? c(palette.yellow, r) : green(r))).join(c(palette.yellow, ', '))}${c(palette.yellow, ')')}` : '';
    const merge = e.parents.length > 1;
    if (oneline) ctx.print(`${graph ? c(palette.red, merge ? '*   ' : '* ') : ''}${c(palette.yellow, e.short)}${refs} ${e.subject}`);
    else {
      ctx.print(`${c(palette.yellow, 'commit ' + e.hash)}${refs}`);
      if (merge) ctx.print(`Merge: ${e.parents.map((p) => p.slice(0, 7)).join(' ')}`);
      ctx.print(`Author: ${e.author} <${e.email ?? ''}>\nDate:   ${new Date(e.date).toString().slice(0, 24)} +0330\n\n    ${e.subject}\n`);
    }
  }
  return 0;
}

export const gitCommand: CommandDef = {
  desc: 'status · log · branch · diff · add · commit · checkout · push · pull', group: 'Git', usage: 'git <command>',
  async run(ctx) {
    const [sub, ...rest] = ctx.args;
    if (!sub || sub === '--help') {
      ctx.print(`usage: git ${dim('<command> [<args>]')}\n\n  ${c(palette.cyan, 'status log show branch diff add restore commit checkout switch merge push pull fetch stash init')}`);
      return 0;
    }
    if (sub === '--version') { ctx.print('git version 2.44.0.windows.1'); return 0; }
    if (sub === 'init') {
      ctx.print(repoRootFor(ctx.cwd) ? `Reinitialized existing Git repository in ${REPO_ROOT}/.git/` : `Initialized empty Git repository in ${ctx.cwd}/.git/\n${dim('(simulated: the web preview has only one repository)')}`);
      return 0;
    }
    if (!repoRootFor(ctx.cwd)) return fail(ctx, 'fatal: not a git repository (or any of the parent directories): .git');
    switch (sub) {
      case 'status': return status(ctx, rest.includes('-s') || rest.includes('--short') || rest.includes('-sb'));
      case 'log': return log({ ...ctx, args: rest });
      case 'show': {
        const e = gitLog(1000, true).find((x) => x.hash.startsWith(rest.find((a) => !a.startsWith('-')) ?? gitLog(1)[0].hash));
        if (!e) return fail(ctx, `fatal: ambiguous argument '${rest[0]}': unknown revision or path not in the working tree.`);
        ctx.print(`${c(palette.yellow, 'commit ' + e.hash)}\nAuthor: ${e.author} <${e.email ?? ''}>\nDate:   ${new Date(e.date).toString().slice(0, 24)} +0330\n\n    ${e.subject}\n`);
        const d = gitShow(e.hash);
        if (d) ctx.print(colorDiff(d.trimEnd()));
        return 0;
      }
      case 'branch': {
        const names = rest.filter((a) => !a.startsWith('-'));
        if (names.length) {
          try { gitCheckout(names[0], true); gitCheckout(gitBranches().find((b) => b.current)?.name ?? 'main'); } catch (e) { return fail(ctx, `fatal: ${(e as Error).message}`); }
          return 0;
        }
        const all = rest.includes('-a');
        for (const b of gitBranches().filter((x) => all || !x.remote)) ctx.print(b.current ? green('* ' + b.name) : b.remote ? `  ${red('remotes/' + b.name)}` : `  ${b.name}`);
        return 0;
      }
      case 'diff': {
        const staged = rest.includes('--staged') || rest.includes('--cached');
        const path = rest.find((a) => !a.startsWith('-'));
        const d = gitDiff(path ? rel(ctx, path) : undefined, staged, { untracked: false });
        if (d) ctx.print(colorDiff(d.trimEnd()));
        return 0;
      }
      case 'add': {
        if (!rest.length) { ctx.print('Nothing specified, nothing added.'); return 0; }
        const paths = rest.filter((a) => a !== '-A' && a !== '--all' || a === '-A').map((p) => rel(ctx, p));
        const missing = gitStage(paths);
        if (missing.length) return fail(ctx, `fatal: pathspec '${rest[paths.indexOf(missing[0])]}' did not match any files`);
        return 0;
      }
      case 'restore': {
        if (rest.includes('--staged')) gitUnstage(rest.filter((a) => !a.startsWith('-')).map((p) => rel(ctx, p)));
        return 0;
      }
      case 'commit': {
        const all = rest.some((a) => a === '-a' || a === '-am');
        const mIdx = rest.findIndex((a) => a === '-m' || a === '-am');
        const msg = mIdx >= 0 ? rest[mIdx + 1] : gitOperation() === 'merge' ? `Merge branch '${gitMergeSource()}'` : undefined;
        if (!msg) return fail(ctx, 'Aborting commit due to empty commit message.');
        if (all) gitStageTracked();
        try {
          const r = gitCommit(msg, rest.includes('--amend'));
          const n = Math.max(1, r.files);
          ctx.print(`[${bold(gitStatus(ctx.cwd)?.branch ?? 'HEAD')} ${c(palette.yellow, r.hash)}] ${msg}\n ${n} file${n > 1 ? 's' : ''} changed, ${green(`${n * 14 + 3} insertions(+)`)}, ${red(`${n * 2} deletions(-)`)}`);
          return 0;
        } catch (e) {
          const m = (e as Error).message;
          ctx.print(m === 'nothing to commit' ? 'no changes added to commit (use "git add" and/or "git commit -a")' : red(m));
          return 1;
        }
      }
      case 'checkout': case 'switch': {
        const create = rest.includes('-b') || rest.includes('-c');
        const ref = rest.filter((a) => !a.startsWith('-')).pop();
        if (!ref) return fail(ctx, 'fatal: missing branch name');
        try {
          const r = gitCheckout(ref, create);
          ctx.print(r === 'created' ? `Switched to a new branch '${ref}'` : r === 'detached' ? `HEAD is now at ${ref.slice(0, 7)}` : `Switched to branch '${ref}'`);
          return 0;
        } catch (e) { return fail(ctx, `error: ${(e as Error).message}`); }
      }
      case 'merge': {
        if (rest.includes('--abort')) {
          if (!gitMergeAbort()) return fail(ctx, 'fatal: There is no merge to abort (MERGE_HEAD missing).');
          return 0;
        }
        ctx.print('Already up to date.');
        return 0;
      }
      case 'stash': {
        if (rest[0] === 'list') for (let i = 0; i < gitStashCount(); i++) ctx.print(`stash@{${i}}: WIP on main: 91c2a8e Introduce backend abstraction layer`);
        else ctx.print(dim('(simulated: stash is read-only in the web preview)'));
        return 0;
      }
      case 'push': {
        ctx.print(dim('Enumerating objects: 11, done.'));
        for (const p of [24, 61, 100]) { await ctx.sleep(120); ctx.print(dim(`Writing objects: ${String(p).padStart(3)}% (${Math.ceil(p / 10)}/10)`)); }
        try {
          const r = gitPush();
          ctx.print(`To github.com:kekenik/kekenik-terminal.git\n   ${c(palette.yellow, 'b7e0d54..3fa9c21')}  ${gitStatus(ctx.cwd)?.branch} -> ${gitStatus(ctx.cwd)?.branch}${r === 'new' ? ' (new branch)' : ''}`);
          return 0;
        } catch (e) { return fail(ctx, `fatal: ${(e as Error).message}`); }
      }
      case 'pull': {
        await ctx.sleep(160);
        const r = gitPull();
        ctx.print(r === 'up-to-date' ? 'Already up to date.' : r === 'fast-forward' ? `Updating b7e0d54..3fa9c21\nFast-forward\n src/ui/Palette.tsx | 12 ${green('+++++++++++')}${red('-')}\n 1 file changed, 11 insertions(+), 1 deletion(-)` : "Merge made by the 'ort' strategy.");
        return 0;
      }
      case 'fetch': await ctx.sleep(120); return 0;
      default: return fail(ctx, `git: '${sub}' is not a git command. See 'git --help'.`);
    }
  },
};
