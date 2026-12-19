import { getBackend } from '../backend';

export const backendClipboard = (text: string): Promise<void> => getBackend().clipboard.writeText(text).catch(() => undefined);
