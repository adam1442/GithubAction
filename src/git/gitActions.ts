import { getController } from '../app/controller';
import { appStore } from '../app/store';
import { toast } from '../ui/Toasts';
import { activeTab } from '../layout/workspace';
import { findLeaf } from '../layout/paneTree';
import { paneCwd, paneShell } from '../terminal/shellIntegration';
import { gitService } from './gitService';
import { backendClipboard } from './clip';

/** Working directory of the focused pane of the active tab (OSC 7 / 9;9, falling back to the leaf's start directory). */
export function activeCwd(): string | null {
  const tab = activeTab(appStore.get().workspace);
  if (!tab) return null;
  return paneCwd(tab.focusedPaneId) ?? findLeaf(tab.root, tab.focusedPaneId)?.cwd ?? null;
}

export function activeRepo(): { cwd: string; status: NonNullable<ReturnType<typeof gitService.peek>['status']> } | null {
  const cwd = activeCwd();
  const status = cwd ? gitService.peek(cwd).status : null;
  return cwd && status ? { cwd, status } : null;
}

/** Types a command into the focused terminal and presses Enter — network git is never run silently. */
export function typeInTerminal(command: string): boolean {
  const view = getController().focusedTerminal();
  const tab = activeTab(appStore.get().workspace);
  if (!view || !tab) { toast('Open a terminal first', 'warn'); return false; }
  if (paneShell.get()[tab.focusedPaneId]?.commandRunning) { toast('A command is still running in this pane', 'warn'); return false; }
  view.typeCommand(command);
  view.focus();
  return true;
}

const fail = (e: unknown): void => { toast(e instanceof Error ? e.message : String(e), 'danger', { duration: 4200 }); };

export async function commitChanges(cwd: string, message: string, amend: boolean): Promise<boolean> {
  try {
    await gitService.commit(cwd, message, amend);
    toast(amend ? 'Commit amended' : 'Committed', 'success', { duration: 1800 });
    return true;
  } catch (e) { fail(e); return false; }
}

export async function checkoutRef(cwd: string, ref: string, create = false): Promise<boolean> {
  try {
    await gitService.checkout(cwd, ref, create);
    toast(create ? `Created and switched to ${ref}` : `Switched to ${ref}`, 'success', { duration: 1800 });
    return true;
  } catch (e) { fail(e); return false; }
}

export async function stagePaths(cwd: string, paths: string[]): Promise<void> { try { await gitService.stage(cwd, paths); } catch (e) { fail(e); } }
export async function unstagePaths(cwd: string, paths: string[]): Promise<void> { try { await gitService.unstage(cwd, paths); } catch (e) { fail(e); } }

export async function copyText(text: string, what: string): Promise<void> {
  await backendClipboard(text);
  toast(`Copied ${what}`, 'info', { duration: 1100 });
}
