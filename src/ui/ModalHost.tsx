import { uiStore } from '../app/ui';
import { useStore } from './hooks';
import { lazyComponent, modalSkeleton } from './lazy';
import { ConfirmClose } from './ConfirmClose';
import { PasteConfirm } from './PasteConfirm';

// heavy, rarely-used surfaces live in their own chunks (split builds); the shell never pays for them at startup
const SettingsView = lazyComponent(() => import('./settings/SettingsView').then((m) => m.SettingsView), modalSkeleton);
const ShortcutsModal = lazyComponent(() => import('./ShortcutsModal').then((m) => m.ShortcutsModal), modalSkeleton);
const ProfilesModal = lazyComponent(() => import('./ProfilesModal').then((m) => m.ProfilesModal), modalSkeleton);
const ProfileEditor = lazyComponent(() => import('./ProfileEditor').then((m) => m.ProfileEditor), modalSkeleton);
const CommandPalette = lazyComponent(() => import('./CommandPalette').then((m) => m.CommandPalette), modalSkeleton);
const Onboarding = lazyComponent(() => import('./Onboarding').then((m) => m.Onboarding));

export function ModalHost() {
  const modal = useStore(uiStore, (s) => s.modal);
  if (!modal) return null;
  switch (modal.kind) {
    case 'shortcuts': return <ShortcutsModal />;
    case 'profiles': return <ProfilesModal />;
    case 'settings': return <SettingsView section={modal.section} />;
    case 'palette': return <CommandPalette key={modal.mode} mode={modal.mode} />;
    case 'onboarding': return <Onboarding />;
    case 'confirmClose': return <ConfirmClose items={modal.items} confirm={modal.confirm} />;
    case 'pasteConfirm': return <PasteConfirm text={modal.text} lines={modal.lines} accept={modal.accept} />;
    case 'profileEditor': return <ProfileEditor key={modal.profileId ?? 'new'} profileId={modal.profileId} back={modal.back} />;
  }
}
