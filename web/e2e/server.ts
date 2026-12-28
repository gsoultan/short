// Runs the real server for the browser tests, with stand-ins for the
// things outside it: DNS, a country database and a webhook's receiver.
import { type ChildProcess, spawn } from 'node:child_process';
import { createSocket } from 'node:dgram';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));

/** Addresses below 128.0.0.0 are in Indonesia, the rest in the United States. */
function countries(): Buffer {
  const text = (s: string) => Buffer.concat([Buffer.from([0x40 | s.length]), Buffer.from(s)]);
  const map = (n: number, ...items: Buffer[]) => Buffer.concat([Buffer.from([0xe0 | n]), ...items]);
  const num = (kind: number, ...bytes: number[]) => Buffer.from([kind | bytes.length, ...bytes]);
  const country = (code: string) => map(1, text('country'), map(1, text('iso_code'), text(code)));
  const [id, us] = [country('ID'), country('US')];
  const left = 1 + 16;
  return Buffer.concat([
    Buffer.from([0, 0, left, 0, 0, left + id.length]),
    Buffer.alloc(16),
    id,
    us,
    Buffer.from('abcdef4d61784d696e642e636f6d', 'hex'),
    map(
      9,
      text('node_count'), num(0xc0, 1),
      text('record_size'), num(0xa0, 24),
      text('ip_version'), num(0xa0, 4),
      text('database_type'), text('Test'),
      text('languages'), Buffer.from([0x00, 0x04]),
      text('binary_format_major_version'), num(0xa0, 2),
      text('binary_format_minor_version'), num(0xa0, 0),
      text('build_epoch'), Buffer.from([0x01, 0x02, 1]),
      text('description'), map(0),
    ),
  ]);
}

export interface Stack {
  url: string;
  /** The link in the log that sets the server up. */
  setupLink: string;
  /** TXT records the DNS server answers with. */
  records: string[];
  /** Where a webhook can be sent, and what arrived there. */
  hook: { url: string; status: number; got: { headers: Record<string, unknown>; body: string }[] };
  /** Open a short link as someone else. */
  visit(path: string, from?: { ip?: string; agent?: string; referer?: string }): Promise<Response>;
  stop(): Promise<void>;
}

export const PHONE =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1';
export const LAPTOP =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36';

/** `isNew` leaves the setup to the test; else it is done, and open to all. */
export async function start(port: number, { isNew = false } = {}): Promise<Stack> {
  const dir = mkdtempSync(join(tmpdir(), 'short-'));
  writeFileSync(join(dir, 'geo.mmdb'), countries());
  writeFileSync(join(dir, 'blocked.txt'), 'unsafe.example\n');

  const records: string[] = [];
  const dns = createSocket('udp4', (question, from) => {
    const head = Buffer.from(question);
    head[2] = 0x81;
    head[3] = records.length ? 0x80 : 0x83;
    head[7] = records.length;
    const answers = records.map((r) =>
      Buffer.concat([Buffer.from([0xc0, 12, 0, 16, 0, 1, 0, 0, 0, 60, 0, r.length + 1, r.length]), Buffer.from(r)]),
    );
    dns.send(Buffer.concat([head, ...answers]), from.port, from.address);
  });
  await new Promise<void>((r) => dns.bind(0, '127.0.0.1', r));

  const hook: Stack['hook'] = { url: '', status: 204, got: [] };
  const receiver = createServer((req, res) => {
    let body = '';
    req.on('data', (d) => {
      body += d;
    });
    req.on('end', () => {
      hook.got.push({ headers: req.headers, body });
      res.writeHead(hook.status).end();
    });
  });
  await new Promise<void>((r) => receiver.listen(0, '127.0.0.1', r));
  hook.url = `http://127.0.0.1:${(receiver.address() as AddressInfo).port}/clicks`;

  const url = `http://localhost:${port}`;
  const child: ChildProcess = spawn(process.env.SHORT_BIN ?? join(root, 'target/debug/short'), {
    cwd: root,
    stdio: ['ignore', 'ignore', 'pipe'],
    env: {
      BASE_URL: url,
      LISTEN: `127.0.0.1:${port}`,
      DATA_DIR: join(dir, 'data'),
      WORKERS: '1',
      TRUST_PROXY: '1',
      GEOIP_DB: join(dir, 'geo.mmdb'),
      BLOCKLIST_URL: '0',
      BLOCKLIST_FILE: join(dir, 'blocked.txt'),
      DNS_SERVER: `127.0.0.1:${dns.address().port}`,
      ALLOW_PRIVATE_WEBHOOKS: '1',
    },
  });
  let [log, setupLink] = ['', ''];
  child.stderr?.on('data', (d) => {
    if (process.env.SHOW_LOG) process.stderr.write(d);
    // A line can come in pieces.
    if (setupLink) return;
    log += d;
    setupLink = /(\S+\/setup#\S+)\n/.exec(log)?.[1] ?? '';
  });
  for (let i = 0; ; i++) {
    if (child.exitCode !== null || i > 200) {
      child.kill();
      throw new Error('the server did not start');
    }
    if (await fetch(`${url}/healthz`).then((r) => r.ok, () => false) && setupLink) break;
    await new Promise((r) => setTimeout(r, 50));
  }

  if (!isNew) {
    const done = await fetch(`${url}/short.ShortService/FinishSetup`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({
        code: setupLink.split('#')[1],
        email: 'admin@example.com',
        password: 'correct horse',
        retentionDays: 365,
        allowSignUp: true,
        allowAnonymous: true,
      }),
    });
    if (!done.ok) throw new Error(`the setup failed: ${await done.text()}`);
  }

  return {
    url,
    setupLink,
    records,
    hook,
    visit: (path, { ip = '200.0.0.1', agent = LAPTOP, referer = '' } = {}) =>
      fetch(url + path, {
        redirect: 'manual',
        headers: { 'x-forwarded-for': ip, 'user-agent': agent, ...(referer && { referer }) },
      }),
    async stop() {
      const ended = new Promise((r) => child.once('exit', r));
      child.kill();
      await ended;
      dns.close();
      receiver.closeAllConnections();
      receiver.close();
      rmSync(dir, { recursive: true });
    },
  };
}
