/** Command registry — every user action is a command with an id, title and default shortcut(s). */
export interface Command {
  id: string;
  title: string;
  category: string;
  shortcuts?: string[];
  /** Let the browser/xterm handle the key natively (e.g. paste events) but still show it in the palette. */
  nativeKey?: boolean;
  /** Registered (shortcut works, shown in the shortcuts list) but not listed in the palette. */
  hidden?: boolean;
  /** Availability predicate; unavailable commands never match a key and are greyed out in listings. */
  when?: () => boolean;
  run(): void | Promise<void>;
}

const registry = new Map<string, Command>();

export function registerCommand(cmd: Command): () => void {
  registry.set(cmd.id, cmd);
  return () => registry.delete(cmd.id);
}

export function listCommands(): Command[] {
  return [...registry.values()];
}

export function getCommand(id: string): Command | undefined {
  return registry.get(id);
}

export async function runCommand(id: string): Promise<void> {
  await registry.get(id)?.run();
}
