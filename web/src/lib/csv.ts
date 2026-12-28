// Reading and writing files of links. All of it runs in a web worker, so
// a large file does not hold up the page.

import { aliasProblem, urlProblem } from './check';
import { endOf } from './format';

export interface Row {
  /** Its place in the file, from 1, without the heading. */
  no: number;
  url: string;
  alias: string;
  host: string;
  /** Seconds; 0 for never. */
  expiresAt: number;
  expires: string;
  problem: string;
  /** The row as it was. */
  cells: string[];
}

export interface Sheet {
  head: string[];
  rows: Row[];
}

export interface Site {
  /** The main short domain. */
  main: string;
  /** Verified domains of the account. */
  own: string[];
}

/** Read CSV, with commas or, as Excel writes it in much of Europe, semicolons. */
export function parse(text: string): string[][] {
  const out: string[][] = [];
  let row: string[] = [];
  let cell = '';
  let quoted = false;
  const src = text.replace(/^\uFEFF/, '');
  const separator = /^[^,\r\n]*;[^,\r\n]*(?:[\r\n]|$)/.test(src) ? ';' : ',';
  const endRow = () => {
    row.push(cell.trim());
    cell = '';
    if (row.some(Boolean)) out.push(row);
    row = [];
  };
  for (let i = 0; i < src.length; i++) {
    const c = src[i];
    if (quoted) {
      if (c !== '"') cell += c;
      else if (src[i + 1] === '"') {
        cell += '"';
        i++;
      } else quoted = false;
    } else if (c === '"' && !cell.trim()) {
      // Elsewhere in a cell, a quote is only a quote.
      cell = '';
      quoted = true;
    } else if (c === separator) {
      row.push(cell.trim());
      cell = '';
    } else if (c === '\n') endRow();
    else if (c !== '\r') cell += c;
  }
  if (quoted) throw new Error(`The quote (") that opens in row ${out.length} is never closed.`);
  endRow();
  return out;
}

const quote = (s: string) => (/[",\r\n]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s);

export const write = (rows: string[][]) => `${rows.map((r) => r.map(quote).join(',')).join('\r\n')}\r\n`;

/** Read a file and say what is wrong with each row. Throws when it has no url column. */
export function check(text: string, name: string, site: Site, now = Date.now() / 1000): Sheet {
  const [head = [], ...lines] = parse(text);
  const at = (column: string) => head.findIndex((h) => h.toLowerCase() === column);
  const [url, ending, domain, expires] = [at('url'), at('ending'), at('domain'), at('expires')];
  if (url < 0) throw new Error(`${name} has no url column. Name the column with the long links “url”.`);
  const seen = new Set<string>();
  const rows = lines.map((cells, i): Row => {
    const get = (n: number) => cells[n] ?? '';
    const alias = get(ending);
    const host = get(domain).toLowerCase() || site.main;
    const until = get(expires);
    const expiresAt = until ? endOf(until) : 0;
    const key = `${host}/${alias}`;
    const problem =
      urlProblem(get(url), 'This row has no link.') ||
      (host !== site.main && !site.own.includes(host) ? `${host} isn’t one of your domains.` : '') ||
      aliasProblem(alias) ||
      (alias && seen.has(key) ? `${key} is in this file twice.` : '') ||
      (until && !(expiresAt > now) ? 'The end date isn’t a date in the future.' : '');
    if (!problem && alias) seen.add(key);
    return { no: i + 1, url: get(url), alias, host, expiresAt, expires: until, problem, cells };
  });
  return { head, rows };
}

/** The rows that were not imported, with why, to be fixed and tried again. */
export function skipped({ head }: Sheet, rows: Row[]): string {
  const old = head.findIndex((h) => h.toLowerCase() === 'problem');
  const keep = (cells: string[]) => head.map((_, i) => cells[i] ?? '').filter((_, i) => i !== old);
  return write([[...keep(head), 'problem'], ...rows.map((r) => [...keep(r.cells), r.problem])]);
}

export const SAMPLE = [
  'url,ending,domain,expires',
  'https://example.com/spring/lookbook,spring,,2099-04-30',
  'https://example.com/spring/stores,stores,,',
  'http://192.168.1.20/drafts/menu,,,',
  'https://example.com/jobs/designer,design-job,,2099-02-15',
  'https://example.com/press/kit,,,',
  'example dot com/typo,,,',
].join('\n');
