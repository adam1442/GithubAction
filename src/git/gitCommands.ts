import { toast } from '../ui/Toasts';
import { registerCommand, type Command } from '../app/commands';
import { activeCwd, activeRepo, copyText, stagePaths, typeInTerminal, unstagePaths } from './gitActions';
import { gitService } from './gitService';
import { gitUi, loadGitUi, openDiff, openPanel, togglePanel } from './gitUi';
import { appStore } from '../app/store';

const enabled = (): boolean => appStore.get().settings.gitEnabled;
const inRepo = (): boolean => enabled() && !!activeRepo();

export function registerGitCommands(): void {
  void loadGitUi();
  const cmds: Command[] = [
    { id: 'git.togglePanel', title: 'Toggle Source Control panel', category: 'Git', shortcuts: ['Ctrl+Shift+G'], when: enabled, run: togglePanel },
    { id: 'git.refresh', title: 'Refresh Git status', category: 'Git', when: enabled, run: async () => { const c = activeCwd(); if (c) await gitService.refresh(c, 'manual', true); toast('Git status refreshed', 'info', { duration: 900 }); } },
    { id: 'git.switchBranch', title: 'Switch branch…', category: 'Git', shortcuts: ['Ctrl+Alt+B'], when: inRepo, run: () => gitUi.set({ branchAnchor: { x: -1, y: -1 } }) },
    { id: 'git.commit', title: 'Commit staged changes…', category: 'Git', when: inRepo, run: () => { openPanel('changes'); gitUi.set({ commitFocus: gitUi.get().commitFocus + 1 }); } },
    { id: 'git.stageAll', title: 'Stage all changes', category: 'Git', when: inRepo, run: async () => { const r = activeRepo(); if (r) await stagePaths(r.cwd, ['.']); } },
    { id: 'git.unstageAll', title: 'Unstage all changes', category: 'Git', when: inRepo, run: async () => { const r = activeRepo(); if (r) await unstagePaths(r.cwd, ['.']); } },
    { id: 'git.openDiff', title: 'Open diff of the first changed file', category: 'Git', when: () => { const s = activeRepo()?.status; return !!s && s.staged.length + s.unstaged.length + s.untracked.length + s.conflicted.length > 0; }, run: () => {
      const r = activeRepo();
      if (!r) return;
      const s = r.status;
      const f = s.conflicted[0] ?? s.unstaged[0] ?? s.staged[0] ?? s.untracked[0];
      openPanel('changes');
      openDiff({ cwd: r.cwd, path: f.path, staged: !s.conflicted.length && !s.unstaged.length && !!s.staged.length, untracked: f.kind === 'untracked' });
    } },
    { id: 'git.copyBranch', title: 'Copy branch name', category: 'Git', when: () => !!activeRepo()?.status.branch, run: async () => { const b = activeRepo()?.status.branch; if (b) await copyText(b, 'branch name'); } },
    { id: 'git.fetch', title: 'Git: fetch (types in terminal)', category: 'Git', when: inRepo, run: () => { typeInTerminal('git fetch --all --prune'); } },
    { id: 'git.pull', title: 'Git: pull (types in terminal)', category: 'Git', when: inRepo, run: () => { typeInTerminal('git pull'); } },
    { id: 'git.push', title: 'Git: push (types in terminal)', category: 'Git', when: inRepo, run: () => { typeInTerminal('git push'); } },
  ];
  cmds.forEach(registerCommand);
}
