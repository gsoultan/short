// What can be said about a link before asking the server, which checks
// everything again. The messages are the server's own.

export const NOT_AN_ADDRESS = 'That isn’t a web address. Check it for spaces or missing parts.';
export const PRIVATE = 'That address is on a private network, so nobody else could open it.';

/** The address `raw` means; one without a scheme gets https. */
export function parseUrl(raw: string): URL | undefined {
  const text = raw.trim();
  const whole = /^[a-z][a-z0-9+-]*:/i.test(text) ? text : `https://${text}`;
  return URL.canParse(whole) ? new URL(whole) : undefined;
}

/** What is wrong with an address to lead to; empty when nothing is. */
export function urlProblem(raw: string, whenEmpty = 'Paste a link to shorten.'): string {
  if (!raw.trim()) return whenEmpty;
  const url = parseUrl(raw);
  if (!url) return NOT_AN_ADDRESS;
  if (!/^https?:$/.test(url.protocol)) return 'Only http and https links can be shortened.';
  const host = url.hostname.replace(/\.$/, '');
  if (host === 'localhost' || /^(127|10|0)\.|^192\.168\.|^172\.(1[6-9]|2\d|3[01])\.|^169\.254\./.test(host)) {
    return PRIVATE;
  }
  if (!host.includes('.') && !host.startsWith('[')) return NOT_AN_ADDRESS;
  return '';
}

export function aliasProblem(alias: string): string {
  return !alias || /^[A-Za-z0-9-]{3,32}$/.test(alias) ? '' : 'Use 3 to 32 letters, numbers or hyphens.';
}

export const emailProblem = (email: string) =>
  /^\S+@\S+\.\S+$/.test(email.trim()) ? '' : 'Enter an email address, like you@example.com.';

export const newPasswordProblem = (password: string) => (password.length >= 10 ? '' : 'Use at least 10 characters.');
