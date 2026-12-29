import { Card } from '@mantine/core';
import { Link } from '@tanstack/react-router';
import type { ReactNode } from 'react';
import { fine, plural, size } from '../lib/format';
import { number, type Seen, useMetrics } from './metrics';
import { Bar } from './parts';

/** How full the machine is, for the first page. Every few seconds is enough there. */
export function ServerUse() {
  const { data, isError } = useMetrics(5);
  return (
    <Card component="section" aria-label="This server" py={16} px={20}>
      <div className="mb-3 flex items-baseline justify-between gap-3">
        <h2 className="text-base font-semibold">This server</h2>
        <Link to="/app/metrics" className="text-[15px] font-medium text-mut underline-offset-4 hover:text-ink hover:underline">
          See all metrics
        </Link>
      </div>
      {isError && (
        <p role="status" className="mb-3 text-bad">
          {data ? 'The server doesn’t answer, so these numbers are old.' : 'The server didn’t say how full it is.'}
        </p>
      )}
      <Meters seen={data} />
    </Card>
  );
}

/** How much is used of the machine's processor, memory and disk. */
export function Meters({ seen }: { seen?: Seen }) {
  const now = seen?.now;
  const last = seen?.points.at(-1);
  const total = number(now?.diskTotal);
  const free = number(now?.diskFree);
  return (
    <dl className="grid grid-cols-3 gap-x-4 sm:gap-x-10">
      <Meter name="CPU" part={last?.machineCpu === undefined ? undefined : last.machineCpu / 100} known={!!seen}>
        {now && `of ${plural(now.cores, 'core')}`}
      </Meter>
      <Amount name="Memory" used={last?.machineMemory} total={number(now?.memoryTotal)} known={!!seen} />
      <Amount name="Storage" used={total === undefined || free === undefined ? undefined : total - free} total={total} known={!!seen} />
    </dl>
  );
}

/** Such as "2.1 of 17 GB", which fits a phone. */
function usedOf(used: string, total: string) {
  const unit = total.slice(total.indexOf(' '));
  return `${used.endsWith(unit) ? used.slice(0, -unit.length) : used} of ${total}`;
}

const Amount = ({ name, used, total, known }: { name: string; used?: number; total?: number; known: boolean }) => (
  <Meter name={name} part={used === undefined || !total ? undefined : used / total} known={known}>
    {used !== undefined && !!total && usedOf(size(used), size(total))}
  </Meter>
);

const Meter = ({ name, part, known, children }: { name: string; part?: number; known: boolean; children?: ReactNode }) => (
  <div className="min-w-0">
    <dt className="text-sm text-mut">{name}</dt>
    <dd>
      <span className="block font-head text-2xl leading-[1.35] font-semibold tabular-nums">
        {part !== undefined ? fine(part * 100) : known ? 'Not known' : '…'}
      </span>
      <span className="my-1.5 block">
        <Bar part={part ?? 0} />
      </span>
      <span className="block min-h-5 text-sm text-mut">{children}</span>
    </dd>
  </div>
);
