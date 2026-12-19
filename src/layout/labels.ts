/** Display label for a pane/tab: `Profile · folder` (the raw OSC title is the working directory in the Mock). */
export function paneLabel(profileName: string, rawTitle?: string): string {
  if (!rawTitle) return profileName;
  const leaf = rawTitle.split(/[\\/]/).filter(Boolean).pop() ?? rawTitle;
  return leaf ? `${profileName} · ${leaf}` : profileName;
}
