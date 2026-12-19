import { getController } from '../../app/controller';

/** Saves text as a file via a transient anchor (desktop builds replace this with a native save dialog). */
export function downloadText(name: string, text: string): void {
  const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 2000);
}

export async function copyText(text: string): Promise<void> { await getController().backend.clipboard.writeText(text); }

export function pickTextFile(accept: string): Promise<string | null> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.onchange = () => { const f = input.files?.[0]; if (!f) { resolve(null); return; } void f.text().then(resolve, () => resolve(null)); };
    input.oncancel = () => resolve(null);
    input.click();
  });
}
