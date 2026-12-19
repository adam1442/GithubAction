import { useState } from 'preact/hooks';
import { updateSettings } from '../app/settings';
import { closeModal } from '../app/ui';
import { Icon } from './icons';
import { Modal } from './Modal';

/** Multi-line paste guard: shows what is about to run. */
export function PasteConfirm({ text, lines, accept }: { text: string; lines: number; accept(): void }) {
  const [never, setNever] = useState(false);
  const preview = text.split(/\r\n|\r|\n/).slice(0, 12);
  const confirm = (): void => { if (never) updateSettings({ pasteWarnMultiline: false }); accept(); };
  return (
    <Modal title={`Paste ${lines} lines?`} subtitle="Each line may run as soon as it is pasted." icon="clipboard" width={560} onClose={closeModal} onSubmit={confirm}
      footer={<>
        <label class="foot-check"><input type="checkbox" checked={never} onChange={(e) => setNever((e.currentTarget as HTMLInputElement).checked)} /> Don’t ask again</label>
        <span class="foot-spacer" />
        <button type="button" class="btn-ghost" onClick={closeModal}>Cancel</button>
        <button type="submit" class="btn-primary" data-autofocus><Icon name="check" size={15} stroke={2} /> Paste</button>
      </>}>
      <pre class="paste-preview">{preview.join('\n')}{lines > 12 ? `\n… ${lines - 12} more lines` : ''}</pre>
    </Modal>
  );
}
