import { Button, Card, FileButton, Progress, SegmentedControl, Select } from '@mantine/core';
import { Code, ConnectError } from '@connectrpc/connect';
import { useQuery } from '@connectrpc/connect-query';
import { Link as To } from '@tanstack/react-router';
import { useEffect, useRef, useState } from 'react';
import { api, explain, isOutage, methods, refreshLinks, useAction } from '../api';
import type { Link } from '../gen/short_pb';
import { download, newId } from '../lib/browser';
import { type Row, SAMPLE, type Sheet } from '../lib/csv';
import { bare, count, day, lastDay, plural } from '../lib/format';
import { checkFile, skippedCsv, writeCsv } from '../lib/worker';
import { Icon } from '../ui/icons';
import { Back, Heading, Page } from '../ui/parts';
import { useMay } from '../ui/role';
import { tell } from '../ui/tell';

/** The most the server takes at once. */
const BATCH = 200;
/** More rows than this are not drawn. */
const SHOWN = 500;
const MOST_BYTES = 20 * 1024 * 1024;

type Step =
  | { at: 'start'; problem?: string }
  | { at: 'check'; file: string; sheet: Sheet }
  | { at: 'run'; done: number; all: number }
  | { at: 'done'; made: number; sheet: Sheet; bad: Row[]; stopped?: string };

const Name = ({ children }: { children: string }) => <span className="code text-ink">{children}</span>;

/** How often a batch is sent when no answer comes. */
const TRIES = 4;

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Create the links, a batch at a time. Returns the rows that failed. */
async function send(rows: Row[], onDone: (n: number) => void, isGone: () => boolean) {
  const bad: Row[] = [];
  for (let i = 0; i < rows.length; i += BATCH) {
    const batch = rows.slice(i, i + BATCH);
    const links = batch.map((r) => ({
      url: r.url,
      alias: r.alias || undefined,
      host: r.host,
      expiresAt: r.expiresAt ? BigInt(r.expiresAt) : undefined,
      // So that sending the batch again makes no link twice.
      requestId: newId(),
    }));
    for (let pause = 5000, silent = 0; ; pause = Math.min(pause * 2, 60_000)) {
      if (isGone()) return { bad: [...bad, ...rows.slice(i)], stopped: 'The import was stopped.' };
      try {
        const { rows: results } = await api.importLinks({ links });
        results.forEach((r, n) => {
          const row = batch[n];
          if (r.error && row) bad.push({ ...row, problem: r.error });
        });
        break;
      } catch (e) {
        const busy = e instanceof ConnectError && e.code === Code.ResourceExhausted;
        if (busy || (isOutage(e) && ++silent < TRIES)) {
          await wait(pause);
          continue;
        }
        const problem = (n: number) =>
          silent && n < BATCH ? 'No answer came, so this link may exist already.' : 'Not tried yet.';
        return { bad: [...bad, ...rows.slice(i).map((r, n) => ({ ...r, problem: problem(n) }))], stopped: explain(e).message };
      }
    }
    onDone(Math.min(i + BATCH, rows.length));
  }
  return { bad };
}

export function Import() {
  const [step, setStep] = useState<Step>({ at: 'start' });
  const may = useMay();
  const [only, setOnly] = useState(false);
  const site = useQuery(methods.getSite, {}, { staleTime: Number.POSITIVE_INFINITY });
  const domains = useQuery(methods.listDomains);
  const running = step.at === 'run';
  const gone = useRef(false);
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
    };
  }, []);
  useEffect(() => {
    if (!running) return;
    const ask = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener('beforeunload', ask);
    return () => window.removeEventListener('beforeunload', ask);
  }, [running]);

  const open = async (file: File | null) => {
    if (!file) return;
    if (file.size > MOST_BYTES) return setStep({ at: 'start', problem: 'That file is too large. The most is 20 MB.' });
    try {
      const own = (domains.data?.domains ?? []).filter((d) => d.verified).map((d) => d.host);
      const sheet = await checkFile(file, { main: site.data?.host ?? '', own });
      setOnly(false);
      setStep(sheet.rows.length ? { at: 'check', file: file.name, sheet } : { at: 'start', problem: `${file.name} has no rows.` });
    } catch (e) {
      setStep({ at: 'start', problem: e instanceof Error ? e.message : String(e) });
    }
  };
  const run = async (sheet: Sheet) => {
    const good = sheet.rows.filter((r) => !r.problem);
    setStep({ at: 'run', done: 0, all: good.length });
    const { bad, stopped } = await send(good, (done) => setStep({ at: 'run', done, all: good.length }), () => gone.current);
    void refreshLinks();
    const all = [...sheet.rows.filter((r) => r.problem), ...bad].sort((a, b) => a.no - b.no);
    setStep({ at: 'done', made: good.length - bad.length, sheet, bad: all, stopped });
  };
  const again = () => setStep({ at: 'start' });

  return (
    <Page>
      <div>
        <Back to="/app" />
        <Heading title={may.edit ? 'Import and export' : 'Export'} />
      </div>
      {may.edit && (
        <Card component="section" pb={24} className="gap-4">
          <div>
            <h2 className="font-head text-lg font-bold">Import links from a CSV file</h2>
            <p className="mt-1 max-w-[680px] text-mut">
              Only a <Name>url</Name> column is needed. <Name>ending</Name>, <Name>domain</Name> and <Name>expires</Name> are optional.
            </p>
          </div>
          {step.at === 'start' && (
            <div
              className="flex flex-col items-center gap-3 rounded-xl border-2 border-dashed border-edge px-5 py-9 text-center"
              onDragOver={(e) => e.preventDefault()}
              onDrop={(e) => {
                e.preventDefault();
                void open(e.dataTransfer.files[0] ?? null);
              }}
            >
              <FileButton accept=".csv,text/csv" onChange={open}>
                {(props) => (
                  <Button {...props} h={52} leftSection={<Icon name="upload" />} disabled={!site.data || domains.isLoading}>
                    Choose a CSV file
                  </Button>
                )}
              </FileButton>
              <button
                type="button"
                className="min-h-11 font-semibold underline"
                onClick={() => open(new File([SAMPLE], 'campaign-links.csv'))}
              >
                Try it with a sample file
              </button>
              {step.problem && (
                <p role="alert" className="font-semibold text-bad">
                  {step.problem}
                </p>
              )}
            </div>
          )}
          {step.at === 'check' && <Check {...step} only={only} setOnly={setOnly} again={again} run={() => run(step.sheet)} />}
          {step.at === 'run' && (
            <div className="flex flex-col gap-2.5 py-3">
              <strong aria-live="polite">
                Importing {count(step.done)} of {plural(step.all, 'link')}
              </strong>
              <Progress value={(step.done / step.all) * 100} size={10} color="var(--bar)" aria-label="Import progress" />
              <p className="text-mut">Keep this page open until it’s done.</p>
            </div>
          )}
          {step.at === 'done' && (
            <div className="flex flex-col gap-3.5">
              <p role="status" className={`flex items-center gap-2.5 font-semibold ${step.stopped ? 'text-bad' : 'text-good'}`}>
                <Icon name={step.stopped ? 'close' : 'check'} />
                {plural(step.made, 'link')} imported{step.bad.length > 0 && `, ${count(step.bad.length)} skipped`}
              </p>
              {step.stopped && <p>{step.stopped} Download the skipped rows and import that file to go on.</p>}
              <div className="flex flex-wrap gap-2.5">
                <Button component={To} to="/app">
                  See your links
                </Button>
                {step.bad.length > 0 && (
                  <Button
                    variant="default"
                    leftSection={<Icon name="download" />}
                    onClick={async () => {
                      download('skipped-rows.csv', 'text/csv', await skippedCsv(step.sheet, step.bad));
                      tell('Downloaded skipped-rows.csv');
                    }}
                  >
                    Download the skipped rows
                  </Button>
                )}
                <Button variant="default" onClick={again}>
                  Import another file
                </Button>
              </div>
            </div>
          )}
        </Card>
      )}
      <Export />
    </Page>
  );
}

function Check({
  file,
  sheet,
  only,
  setOnly,
  again,
  run,
}: { file: string; sheet: Sheet; only: boolean; setOnly: (on: boolean) => void; again: () => void; run: () => void }) {
  const bad = sheet.rows.filter((r) => r.problem);
  const good = sheet.rows.length - bad.length;
  const rows = only ? bad : sheet.rows;
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
        <p>
          <strong>{file}</strong> has {plural(sheet.rows.length, 'row')}.{' '}
          {bad.length ? `${count(good)} can be imported, ${count(bad.length)} can’t.` : 'All of them can be imported.'}
        </p>
        <Button variant="default" onClick={again}>
          Choose another file
        </Button>
      </div>
      <SegmentedControl
        aria-label="Show rows"
        className="self-start"
        value={only ? 'bad' : 'all'}
        onChange={(v) => setOnly(v === 'bad')}
        data={[
          { value: 'all', label: 'All rows' },
          { value: 'bad', label: `Needs fixing (${count(bad.length)})` },
        ]}
      />
      <ul tabIndex={0} aria-label="Rows in the file" className="max-h-[420px] divide-y divide-line overflow-y-auto rounded-xl border border-line">
        {rows.slice(0, SHOWN).map((r) => (
          <li key={r.no} className="flex flex-wrap items-center gap-x-5 gap-y-0.5 px-4 py-3">
            <span className="w-9 flex-none text-sm text-mut tabular-nums">{r.no}</span>
            <div className="min-w-0 flex-[3_1_230px]">
              <div className="code text-[15px]">
                {r.host}/{r.alias || '…'}
              </div>
              <div className="truncate text-sm text-mut">{bare(r.url)}</div>
            </div>
            <span className={`flex-[2_1_240px] text-[15px] ${r.problem ? 'font-semibold text-bad' : 'text-mut'}`}>
              {r.problem || (r.expiresAt ? `Works until ${day(r.expiresAt - 1)}` : r.alias ? 'Ready' : 'Ready, with a random ending')}
            </span>
          </li>
        ))}
        {!rows.length && <li className="px-4 py-3 text-mut">Nothing needs fixing.</li>}
      </ul>
      {rows.length > SHOWN && <p className="text-mut">These are the first {SHOWN} rows. All of them are imported.</p>}
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2.5">
        <Button h={48} disabled={!good} onClick={run}>
          Import {plural(good, 'link')}
        </Button>
        {bad.length > 0 && <span className="text-mut">The rest are skipped. You can download them and fix them.</span>}
      </div>
    </div>
  );
}

function Export() {
  const may = useMay();
  const [which, setWhich] = useState('all');
  const overview = useQuery(methods.getOverview);
  const total = overview.data?.links;
  const save = useAction(async () => {
    const links: Link[] = [];
    let cursor = '';
    do {
      const page = await api.listLinks({ status: which === 'all' ? '' : which, limit: 200, cursor });
      links.push(...page.links);
      cursor = page.next;
    } while (cursor);
    const rows = links.map((l) => [l.url, l.code, l.host, lastDay(l.expiresAt), String(l.clicks)]);
    download('short-links.csv', 'text/csv', await writeCsv([['url', 'ending', 'domain', 'expires', 'clicks'], ...rows]));
    tell('Downloaded short-links.csv');
  });
  return (
    <Card component="section" pb={24} className="gap-3.5">
      <div>
        <h2 className="font-head text-lg font-bold">Export {may.shares ? 'the team’s' : 'your'} links</h2>
        <p className="mt-1 text-mut">
          A CSV file with each link, where it goes, its end date and its clicks. It can be imported again later. Passwords and country,
          device and split rules aren’t in it.
        </p>
      </div>
      <div className="flex flex-wrap gap-2.5">
        <Select
          aria-label="Links to export"
          w={240}
          value={which}
          onChange={(v) => setWhich(v ?? 'all')}
          data={[
            { value: 'all', label: 'All links' },
            { value: 'active', label: 'Active links only' },
          ]}
        />
        <Button
          variant="ink"
          h={48}
          leftSection={<Icon name="download" />}
          disabled={total === 0n}
          loading={save.isPending}
          onClick={() => save.mutate()}
        >
          {which === 'active' ? 'Download active links' : total === undefined ? 'Download links' : `Download ${plural(total, 'link')}`}
        </Button>
      </div>
    </Card>
  );
}
