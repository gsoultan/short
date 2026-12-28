// A link's rules and split, as the page that edits them has them.

import type { Target } from '../gen/short_pb';
import { urlProblem } from './check';

/** People from a country, or on a kind of device. Empty means any. */
export interface Rule {
  id?: bigint;
  country: string;
  device: string;
  url: string;
}

/** One of the addresses everyone else is split between. */
export interface Side {
  id?: bigint;
  url: string;
  weight: number | string;
}

export interface Plan {
  rules: Rule[];
  /** The first is the link's own address. */
  sides: Side[];
}

export const planOf = (link: { url: string; weight: number; targets: Target[] }): Plan => ({
  rules: link.targets
    .filter((t) => t.country || t.device)
    .map((t) => ({ id: t.id, country: t.country ?? '', device: t.device ?? '', url: t.url })),
  sides: [
    { url: link.url, weight: link.weight || 1 },
    ...link.targets.filter((t) => !t.country && !t.device).map((t) => ({ id: t.id, url: t.url, weight: t.weight ?? 1 })),
  ],
});

export const targetsOf = ({ rules, sides }: Plan) => [
  ...rules.map((r) => ({ id: r.id, url: r.url.trim(), country: r.country || undefined, device: r.device || undefined })),
  ...sides.slice(1).map((s) => ({ id: s.id, url: s.url.trim(), weight: Number(s.weight) })),
];

/** The form's name for what the server calls `field`. */
export function fieldOf(field: string, { rules }: Plan): string {
  if (field === 'url') return 'sides[0].url';
  const i = Number(/^targets\[(\d+)\]\.url$/.exec(field)?.[1] ?? Number.NaN);
  if (Number.isNaN(i)) return field;
  return i < rules.length ? `rules[${i}].url` : `sides[${i - rules.length + 1}].url`;
}

const covers = (a: Rule, b: Rule) => (!a.country || a.country === b.country) && (!a.device || a.device === b.device);

export function planProblems({ rules, sides }: Plan): Record<string, string> {
  const out: Record<string, string> = {};
  const empty = 'Enter the address to send them to.';
  rules.forEach((r, i) => {
    out[`rules[${i}].url`] =
      urlProblem(r.url, empty) ||
      (!r.country && !r.device ? 'Choose a country or a device. Everyone else is set below.' : '') ||
      (rules.slice(0, i).some((x) => covers(x, r)) ? 'A rule above already covers these people, so this one is never used.' : '');
  });
  sides.forEach((s, i) => {
    const w = Number(s.weight);
    const badWeight = sides.length > 1 && !(Number.isInteger(w) && w >= 1 && w <= 1000);
    out[`sides[${i}].url`] = urlProblem(s.url, empty) || (badWeight ? 'Use a whole weight from 1 to 1,000.' : '');
  });
  return out;
}

export const shareOf = (side: Side, { sides }: Plan) => {
  const all = sides.reduce((n, s) => n + (Number(s.weight) || 0), 0);
  return all ? (Number(side.weight) || 0) / all : 0;
};

/** Where a visitor goes: one address, or each with its share. */
export function outcome(plan: Plan, country: string, device: string): { url: string; share?: number }[] {
  const hit = plan.rules.find((r) => covers(r, { country, device, url: '' }));
  if (hit) return [{ url: hit.url }];
  if (plan.sides.length === 1) return plan.sides.map(({ url }) => ({ url }));
  return plan.sides.map((s) => ({ url: s.url, share: shareOf(s, plan) }));
}
