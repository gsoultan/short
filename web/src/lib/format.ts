const locale = 'en-US';

export const count = (n: number | bigint) => n.toLocaleString(locale);
export const plural = (n: number | bigint, word: string) => `${count(n)} ${word}${Number(n) === 1 ? '' : 's'}`;

const ms = (seconds: bigint | number) => Number(seconds) * 1000;
const inThisYear = (d: Date) => d.getFullYear() === new Date().getFullYear();

/** A day, such as "Dec 27", with the year when it is another one. */
export function day(seconds: bigint | number): string {
  const d = new Date(ms(seconds));
  return d.toLocaleDateString(locale, {
    month: 'short',
    day: 'numeric',
    year: inThisYear(d) ? undefined : 'numeric',
  });
}

/** A day of statistics, which the server counts in UTC. */
export const utcDay = (seconds: bigint | number) =>
  new Date(ms(seconds)).toLocaleDateString(locale, { month: 'short', day: 'numeric', timeZone: 'UTC' });

export const time = (seconds: bigint | number) =>
  new Date(ms(seconds)).toLocaleString(locale, {
    month: 'short',
    day: 'numeric',
    hour: 'numeric',
    minute: '2-digit',
  });

/** How long until or since, such as "in 10 minutes" or "4 minutes ago". */
export function relative(seconds: bigint | number, now = Date.now()): string {
  const s = Math.round((ms(seconds) - now) / 1000);
  const [n, unit] =
    Math.abs(s) < 60
      ? [s, 'second' as const]
      : Math.abs(s) < 3600
        ? [Math.round(s / 60), 'minute' as const]
        : Math.abs(s) < 86_400
          ? [Math.round(s / 3600), 'hour' as const]
          : [Math.round(s / 86_400), 'day' as const];
  return new Intl.RelativeTimeFormat(locale, { numeric: 'auto' }).format(n, unit);
}

/** An address without the parts that say nothing. */
export const bare = (url: string) => url.replace(/^https?:\/\/(www\.)?/, '').replace(/^([^/?#]+)\/$/, '$1');

/** A percentage that may be small, like "0.4%". */
export const fine = (n: number) => `${n.toLocaleString(locale, { maximumFractionDigits: n < 10 ? 1 : 0 })}%`;

/** A time of day to the second. */
export const clock = (ms: number) => new Date(ms).toLocaleTimeString(locale);

/** A percentage of a whole, rounded. */
export const percent = (part: number, whole: number) => `${whole ? Math.round((part / whole) * 100) : 0}%`;

// A link's last day is a whole one where its owner is, so it ends when
// the next day starts there.

/** The moment after `date` (YYYY-MM-DD) ends, in seconds; NaN for nonsense. */
export function endOf(date: string): number {
  const m = /^(\d{4})-(\d\d)-(\d\d)$/.exec(date);
  if (!m) return Number.NaN;
  const [y, mo, d] = [Number(m[1]), Number(m[2]) - 1, Number(m[3])];
  const same = new Date(y, mo, d);
  if (same.getMonth() !== mo || same.getDate() !== d) return Number.NaN;
  return new Date(y, mo, d + 1).getTime() / 1000;
}

const isoDate = (d: Date) =>
  [d.getFullYear(), String(d.getMonth() + 1).padStart(2, '0'), String(d.getDate()).padStart(2, '0')].join('-');

/** The last day of something that ends at `seconds`; empty when it does not. */
export const lastDay = (seconds: bigint | number) => (Number(seconds) ? isoDate(new Date(ms(seconds) - 1000)) : '');
export const today = () => isoDate(new Date());

/** How long click history can be kept, in days. */
export const KEEP = [
  { value: '90', label: '90 days' },
  { value: '365', label: '1 year' },
  { value: '730', label: '2 years' },
];

/** A number of bytes, like "42 GB". */
export function size(bytes: bigint | number) {
  const units = ['byte', 'kilobyte', 'megabyte', 'gigabyte', 'terabyte'];
  let [n, i] = [Number(bytes), 0];
  if (!n) return '0 bytes';
  for (; n >= 1000 && i < units.length - 1; i++) n /= 1000;
  return n.toLocaleString('en-US', { style: 'unit', unit: units[i], maximumFractionDigits: n < 10 ? 1 : 0 });
}
