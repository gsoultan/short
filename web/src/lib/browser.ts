/** Copy text; also works where the page is not served over HTTPS. */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const box = document.createElement('textarea');
    box.value = text;
    box.style.cssText = 'position:fixed;opacity:0';
    // Inside an open dialog, which would take the focus back.
    (document.activeElement?.closest('[role=dialog]') ?? document.body).append(box);
    const before = document.activeElement;
    box.select();
    const ok = document.execCommand('copy');
    box.remove();
    if (before instanceof HTMLElement) before.focus();
    return ok;
  }
}

/** Save text as a file. */
export function download(name: string, type: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type }));
  const a = document.createElement('a');
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}
