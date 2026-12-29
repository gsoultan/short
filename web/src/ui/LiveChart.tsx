import { type PointerEvent, useState } from 'react';
import { clock } from '../lib/format';

/** Values over time; `at` is in milliseconds. One that is missing leaves a gap. */
export type Moment<K extends string> = { at: number } & { [k in K]?: number };

export interface Series<K extends string> {
  name: K;
  label: string;
  color: string;
}

const MINUTE = 60_000;
/** Longer than this without a value, and the line breaks. */
const GAP = 3500;

/** The first of 1, 2, 5, 10, 20… that is not below `n`. */
export function roundUp(n: number): number {
  if (!(n > 0)) return 1;
  const unit = 10 ** Math.floor(Math.log10(n));
  return ([1, 2, 5].find((x) => x * unit >= n) ?? 10) * unit;
}

/**
 * Lines that move every second. It is drawn by hand because a chart
 * library lays everything out again each time, which keeps the browser busy.
 */
export function LiveChart<K extends string>({ points, series, minutes, format, label }: {
  points: Moment<K>[];
  series: Series<K>[];
  minutes: number;
  format: (n: number) => string;
  label: string;
}) {
  const [hover, setHover] = useState<number>();
  const end = points.at(-1)?.at ?? 0;
  const span = minutes * MINUTE;
  const value = (p: Moment<K>, k: K) => p[k] as number | undefined;
  const top = roundUp(Math.max(0, ...points.flatMap((p) => series.map((s) => value(p, s.name) ?? 0))));
  const x = (at: number) => 100 - ((end - at) / span) * 100;
  const y = (n: number) => 100 - (n / top) * 100;

  const line = (k: K) => {
    let [path, before] = ['', Number.NEGATIVE_INFINITY];
    for (const p of points) {
      const v = value(p, k);
      if (v === undefined) continue;
      path += `${p.at - before > GAP ? 'M' : 'L'}${x(p.at).toFixed(2)} ${y(v).toFixed(2)}`;
      before = p.at;
    }
    return path;
  };

  // What the pointer is over stays under it while the lines move on.
  const near = hover === undefined ? undefined : points.findLast((p) => x(p.at) <= hover + 0.2);
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    setHover(((e.clientX - box.left) / box.width) * 100);
  };

  return (
    <div role="img" aria-label={label} className="text-[13px] text-mut">
      {series.length > 1 && (
        <div className="mb-3 flex flex-wrap gap-x-4 gap-y-1">
          {series.map((s) => (
            <span key={s.name} className="flex items-center gap-1.5">
              <span className="h-0.5 w-4 rounded" style={{ background: s.color }} />
              {s.label}
            </span>
          ))}
        </div>
      )}
      <div className="flex gap-2">
        <div className="flex h-40 w-14 flex-none flex-col justify-between text-right leading-none tabular-nums">
          {[top, top / 2, 0].map((n) => (
            <span key={n} className="-my-1.5">
              {format(n)}
            </span>
          ))}
        </div>
        <div className="relative h-40 min-w-0 flex-1" onPointerMove={move} onPointerDown={move} onPointerLeave={() => setHover(undefined)}>
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" className="absolute inset-0 size-full overflow-visible">
            {[0, 50, 100].map((n) => (
              <path key={n} d={`M0 ${n}H100`} stroke="var(--line)" vectorEffect="non-scaling-stroke" />
            ))}
            {/* The first is the one to read, so it lies on top. */}
            {series.toReversed().map((s) => (
              <path
                key={s.name}
                d={line(s.name)}
                fill="none"
                stroke={s.color}
                strokeWidth={2}
                strokeLinejoin="round"
                strokeLinecap="round"
                vectorEffect="non-scaling-stroke"
              />
            ))}
            {near && <path d={`M${x(near.at)} 0V100`} stroke="var(--edge)" vectorEffect="non-scaling-stroke" />}
          </svg>
          {near && (
            <div
              className="pointer-events-none absolute top-0 z-10 rounded-lg border border-line bg-panel px-3 py-2 whitespace-nowrap"
              style={x(near.at) < 50 ? { left: `calc(${x(near.at)}% + 8px)` } : { right: `calc(${100 - x(near.at)}% + 8px)` }}
            >
              <div>{clock(near.at)}</div>
              {series.map((s) => {
                const v = value(near, s.name);
                return (
                  <div key={s.name} className="flex items-center gap-1.5">
                    <span className="h-0.5 w-3 rounded" style={{ background: s.color }} />
                    <strong className="text-ink tabular-nums">{v === undefined ? 'Not known' : format(v)}</strong>
                    {series.length > 1 && s.label}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
      <div className="mt-2 flex justify-between pl-16">
        <span>{minutes} minutes ago</span>
        <span>Now</span>
      </div>
    </div>
  );
}
