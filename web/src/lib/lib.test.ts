import { describe, expect, it } from 'vitest';
import { aliasProblem, urlProblem } from './check';
import { check, parse, SAMPLE, skipped, write } from './csv';
import { bare, endOf, fine, lastDay, relative, size } from './format';
import { fieldOf, outcome, planOf, planProblems, targetsOf } from './routes';

const site = { main: 'sho.rt', own: ['go.example.com'] };
const NOW = Date.UTC(2026, 11, 28) / 1000;

describe('measures', () => {
  it('are short and keep what matters', () => {
    expect([0, 1, 519_000, 1_700_000_000].map(size)).toEqual(['0 bytes', '1 byte', '519 kB', '1.7 GB']);
    expect([0, 0.04, 0.44, 34.4].map(fine)).toEqual(['0%', '0%', '0.4%', '34%']);
  });
});

describe('addresses', () => {
  it('accepts what the server accepts', () => {
    for (const ok of ['example.com', ' https://example.com/a?b=c ', 'http://8.8.8.8/', 'example.com:8080/x', 'https://bücher.example']) {
      expect(urlProblem(ok), ok).toBe('');
    }
  });
  it('explains what is wrong', () => {
    expect(urlProblem('')).toMatch('Paste a link');
    expect(urlProblem('ftp://example.com')).toMatch('Only http and https');
    for (const bad of ['word', 'two words', 'https://']) expect(urlProblem(bad), bad).toMatch('isn’t a web address');
    for (const bad of ['http://localhost:3000', 'http://192.168.1.1', '10.0.0.1']) expect(urlProblem(bad), bad).toMatch('private network');
  });
  it('checks endings', () => {
    expect(aliasProblem('')).toBe('');
    expect(aliasProblem('my-Launch2')).toBe('');
    for (const bad of ['ab', 'a b c', 'x'.repeat(33), 'é-é-é']) expect(aliasProblem(bad), bad).not.toBe('');
  });
  it('shows the part that matters', () => {
    expect(bare('https://www.example.com/')).toBe('example.com');
    expect(bare('https://example.com/a/')).toBe('example.com/a/');
  });
});

describe('dates', () => {
  it('lets a link work through its last day', () => {
    const end = endOf('2026-12-31');
    expect(new Date(end * 1000)).toEqual(new Date(2027, 0, 1));
    expect(lastDay(end)).toBe('2026-12-31');
    expect(lastDay(BigInt(end))).toBe('2026-12-31');
    expect(lastDay(0n)).toBe('');
  });
  it('refuses days that do not exist', () => {
    for (const bad of ['2026-02-30', '2026-13-01', '31/12/2026', 'soon']) expect(endOf(bad), bad).toBeNaN();
  });
  it('says how long ago', () => {
    expect(relative(1000 - 240, 1_000_000)).toBe('4 minutes ago');
    expect(relative(1000 + 7200, 1_000_000)).toBe('in 2 hours');
  });
});

describe('CSV', () => {
  it('reads quotes, line ends and a byte order mark', () => {
    expect(parse('\uFEFFurl,ending\r\n"https://a.example/?q=a,b","say ""hi"""\n\n , \nx,"two\nlines"')).toEqual([
      ['url', 'ending'],
      ['https://a.example/?q=a,b', 'say "hi"'],
      ['x', 'two\nlines'],
    ]);
  });
  it('takes a quote inside a cell as it is', () => {
    expect(parse('url,ending\nhttps://a.example/5"tv,x\nhttps://b.example,y')).toHaveLength(3);
    expect(() => parse('url\n"https://a.example\nhttps://b.example')).toThrow('in row 1 is never closed');
  });
  it('reads semicolons', () => {
    expect(parse('url;ending\nhttps://a.example/?q=1,2;x')[1]).toEqual(['https://a.example/?q=1,2', 'x']);
  });
  it('writes what it reads', () => {
    const rows = [['a,b', 'c"d'], ['e\nf', '']];
    expect(parse(write(rows))).toEqual(rows);
  });
  it('needs a url column, in any place and case', () => {
    expect(() => check('link\nhttps://a.example', 'x.csv', site)).toThrow('x.csv has no url column');
    expect(check('Ending,URL\nabc,https://a.example', 'x.csv', site).rows[0]).toMatchObject({ alias: 'abc', url: 'https://a.example', problem: '' });
  });
  it('says what is wrong with each row', () => {
    const text = [
      'url,ending,domain,expires',
      'https://a.example,one,,',
      'https://a.example,one,sho.rt,',
      'https://a.example,one,GO.example.com,2027-01-01',
      'https://a.example,,other.example,',
      'https://a.example,,,2020-01-01',
      'https://a.example,,,never',
      'https://a.example,a,,',
      ',x-y-z,,',
      'https://a.example',
    ].join('\n');
    expect(check(text, 'x.csv', site, NOW).rows.map((r) => r.problem)).toEqual([
      '',
      'sho.rt/one is in this file twice.',
      '',
      'other.example isn’t one of your domains.',
      'The end date isn’t a date in the future.',
      'The end date isn’t a date in the future.',
      'Use 3 to 32 letters, numbers or hyphens.',
      'This row has no link.',
      '',
    ]);
  });
  it('gives back the skipped rows with their problem, once', () => {
    const sheet = check(SAMPLE, 'x.csv', site, NOW);
    const bad = sheet.rows.filter((r) => r.problem);
    expect(bad).toHaveLength(2);
    const file = skipped(sheet, bad);
    const again = check(file, 'y.csv', site, NOW);
    expect(again.head).toEqual(['url', 'ending', 'domain', 'expires', 'problem']);
    expect(skipped(again, again.rows)).toBe(file);
  });
  it('reads 50,000 rows quickly', () => {
    const text = `url,ending\n${Array.from({ length: 50_000 }, (_, i) => `https://example.com/${i},row-${i}`).join('\n')}`;
    const start = performance.now();
    expect(check(text, 'x.csv', site).rows).toHaveLength(50_000);
    expect(performance.now() - start).toBeLessThan(5000);
  });
});

describe('rules and split', () => {
  const t = (id: bigint, url: string, more: object = {}) => ({ $typeName: 'short.Target' as const, id, url, ...more });
  const link = {
    url: 'https://main.example',
    weight: 3,
    targets: [t(1n, 'https://b.example', { weight: 1 }), t(2n, 'https://id.example', { country: 'ID' }), t(3n, 'https://phone.example', { device: 'phone' })],
  };
  const plan = planOf(link);

  it('keeps ids and puts rules first', () => {
    expect(plan.sides.map((s) => s.weight)).toEqual([3, 1]);
    expect(targetsOf(plan).map((x) => x.id)).toEqual([2n, 3n, 1n]);
  });
  it('finds where a visitor goes', () => {
    expect(outcome(plan, 'ID', 'phone')).toEqual([{ url: 'https://id.example' }]);
    expect(outcome(plan, 'US', 'phone')).toEqual([{ url: 'https://phone.example' }]);
    expect(outcome(plan, 'US', 'tablet')).toEqual([
      { url: 'https://main.example', share: 0.75 },
      { url: 'https://b.example', share: 0.25 },
    ]);
  });
  it('puts the server’s problems beside the right address', () => {
    expect(fieldOf('url', plan)).toBe('sides[0].url');
    expect(fieldOf('targets[1].url', plan)).toBe('rules[1].url');
    expect(fieldOf('targets[2].url', plan)).toBe('sides[1].url');
    expect(fieldOf('targets', plan)).toBe('targets');
  });
  it('finds rules that say nothing or are never used', () => {
    const url = 'https://a.example';
    const p = planProblems({
      rules: [
        { country: '', device: 'phone', url },
        { country: 'ID', device: 'phone', url },
        { country: '', device: '', url },
      ],
      sides: [{ url, weight: 1 }, { url: '', weight: 1 }, { url, weight: 0 }],
    });
    expect(p['rules[0].url']).toBe('');
    expect(p['rules[1].url']).toMatch('already covers');
    expect(p['rules[2].url']).toMatch('Choose a country or a device');
    expect(p['sides[1].url']).toMatch('Enter the address');
    expect(p['sides[2].url']).toMatch('whole weight');
  });
});
