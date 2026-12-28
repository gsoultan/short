import { check, type Row, type Sheet, type Site, skipped, write } from './csv';

export type Job =
  | { kind: 'check'; file: File; site: Site }
  | { kind: 'skipped'; sheet: Sheet; rows: Row[] }
  | { kind: 'write'; rows: string[][] };

const run = async (job: Job) => {
  switch (job.kind) {
    case 'check':
      return check(await job.file.text(), job.file.name, job.site);
    case 'skipped':
      return skipped(job.sheet, job.rows);
    case 'write':
      return write(job.rows);
  }
};

self.onmessage = async ({ data }: MessageEvent<Job>) => {
  try {
    self.postMessage({ done: await run(data) });
  } catch (e) {
    self.postMessage({ failed: e instanceof Error ? e.message : String(e) });
  }
};
