import type { Row, Sheet, Site } from './csv';
import type { Job } from './csv.worker';

/** Run one job in a worker of its own. */
function run<T>(job: Job): Promise<T> {
  const worker = new Worker(new URL('./csv.worker.ts', import.meta.url), { type: 'module' });
  return new Promise<T>((resolve, reject) => {
    worker.onmessage = ({ data }: MessageEvent<{ done: T } | { failed: string }>) => {
      if ('failed' in data) reject(new Error(data.failed));
      else resolve(data.done);
    };
    worker.onerror = () => reject(new Error('That file couldn’t be read.'));
    worker.postMessage(job);
  }).finally(() => worker.terminate());
}

export const checkFile = (file: File, site: Site) => run<Sheet>({ kind: 'check', file, site });
export const skippedCsv = (sheet: Sheet, rows: Row[]) => run<string>({ kind: 'skipped', sheet, rows });
export const writeCsv = (rows: string[][]) => run<string>({ kind: 'write', rows });
