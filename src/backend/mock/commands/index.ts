import { BOLD, RESET, bold, c, dim, fg, palette, padEndW } from '../ansi';
import type { CommandDef } from '../shellTypes';
import { buildCommands } from './build';
import { coreCommands } from './core';
import { demoCommands } from './demos';
import { gitCommand } from './git';
import { npmsim } from './npmsim';
import { tuiCommand } from './tui';

const help: CommandDef = {
  desc: 'Show this help',
  group: 'System',
  run(ctx) {
    const groups: CommandDef['group'][] = ['Files', 'System', 'Git', 'Showcase'];
    ctx.print();
    ctx.print(`  ${fg(palette.violet)}${BOLD}Kekenik demo shell${RESET} ${dim('— a simulated shell for the web preview')}`);
    for (const g of groups) {
      ctx.print();
      ctx.print(`  ${c(palette.pink, g.toUpperCase(), BOLD)}`);
      for (const [name, def] of Object.entries(registry).filter(([, d]) => d.group === g)) {
        ctx.print(`    ${c(palette.cyan, padEndW(name, 11))}${dim(def.desc)}`);
      }
    }
    ctx.print();
    ctx.print(`  ${bold('Keys')}  ${dim('Tab complete · ↑↓ history · Ctrl+A/E/U/K/W edit · Ctrl+L clear · Ctrl+C cancel')}`);
    ctx.print(`        ${dim('Ctrl+Shift+C/V copy/paste · Ctrl +/−/0 zoom · F11 maximize')}`);
    ctx.print();
  },
};

export const registry: Record<string, CommandDef> = { help, ...coreCommands, git: gitCommand, ...demoCommands, ...buildCommands, tui: tuiCommand, npmsim };

/** Alias → [command, ...implicit args]. Lets Windows-style names work in every profile. */
export const aliases: Record<string, string[]> = {
  ll: ['ls', '-l'], la: ['ls', '-a'], dir: ['ls'], gci: ['ls'], 'get-childitem': ['ls'], cls: ['clear'], 'clear-host': ['clear'],
  type: ['cat'], more: ['cat'], less: ['cat'], md: ['mkdir'], sl: ['cd'], chdir: ['cd'], 'set-location': ['cd'], 'get-location': ['pwd'],
  del: ['rm'], 'remove-item': ['rm', '-r'], '?': ['help'], neo: ['neofetch'], fetch: ['neofetch'],
};

export const commandNames = (): string[] => Object.keys(registry);
