import { closeModal } from '../app/ui';
import { Icon } from './icons';
import { Modal } from './Modal';

/** Shown when the window is closed while commands still run (desktop): lists them, closing stops them. */
export function ConfirmClose({ items, confirm }: { items: string[]; confirm(): void }) {
  const n = items.length;
  return (
    <Modal title="Close Kekenik Terminal?" subtitle={n === 1 ? 'A command is still running.' : `${n} commands are still running.`} icon="alertTriangle" width={460} onClose={closeModal} onSubmit={confirm}
      footer={<>
        <span class="foot-spacer" />
        <button type="button" class="btn-ghost" data-autofocus onClick={closeModal}>Keep running</button>
        <button type="submit" class="btn-primary"><Icon name="check" size={15} stroke={2} /> Close and stop</button>
      </>}>
      <ul class="cc-list">{items.map((label, i) => <li key={i}>{label}</li>)}</ul>
      <p class="cc-hint">Stopping ends these processes and everything they started.</p>
    </Modal>
  );
}
