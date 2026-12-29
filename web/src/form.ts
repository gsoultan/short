import { type FormApi, useForm } from '@tanstack/react-form';
import { useRef } from 'react';
import { explain } from './api';
import { tell } from './ui/tell';

type Problems = Record<string, string | undefined>;

interface Options<T> {
  initial: T;
  /** What is wrong with each field, by its name in the form. */
  check?: (value: T) => Problems;
  save: (value: T, reset: () => void) => Promise<void>;
  /** The form's name for a field of the server. */
  rename?: (field: string, value: T) => string;
}

const some = (p: Problems) => {
  const fields = Object.fromEntries(Object.entries(p).filter(([, v]) => v));
  return Object.keys(fields).length ? { fields } : undefined;
};

/**
 * A form that shows problems under their fields when it is sent, both the
 * ones found here and the server's.
 */
export function useFields<T extends object>({ initial, check, save, rename = (f) => f }: Options<T>) {
  const ref = useRef<HTMLFormElement>(null);
  const showFirst = () =>
    requestAnimationFrame(() => ref.current?.querySelector<HTMLElement>('[aria-invalid=true]')?.focus());

  const form = useForm({
    defaultValues: initial,
    canSubmitWhenInvalid: true,
    validators: { onSubmit: ({ value }: { value: T }) => some(check?.(value) ?? {}) },
    onSubmitInvalid: showFirst,
    onSubmit: async ({ value, formApi }) => {
      try {
        await save(value, () => formApi.reset());
      } catch (e) {
        const { message, fields } = explain(e);
        const known = Object.entries(fields)
          .map(([k, v]) => [rename(k, value), v] as const)
          .filter(([k]) => formApi.getFieldInfo(k as never)?.instance);
        if (!known.length) return tell(message);
        // The types want the exact names of T's fields.
        (formApi as unknown as AnyForm).setErrorMap({ onSubmit: { fields: Object.fromEntries(known) } });
        showFirst();
      }
    },
  });

  return {
    form,
    /** Pass these to the form element. */
    props: {
      ref,
      noValidate: true,
      onSubmit: (e: React.FormEvent) => {
        e.preventDefault();
        e.stopPropagation();
        // A problem found the last time would stop it, even one that is solved now.
        void form.validateAllFields('change').then(() => form.handleSubmit());
      },
    },
  };
}

type AnyForm = Pick<
  // biome-ignore lint: the library's own "any form"
  FormApi<any, any, any, any, any, any, any, any, any, any, any, any>,
  'setErrorMap'
>;

/**
 * What a text input needs from its field. Leaving it is not passed on: that
 * would hide its problem and move what is about to be clicked.
 */
export const text = (f: {
  state: { value: string; meta: { errors: unknown[] } };
  handleChange: (v: string) => void;
}) => ({
  value: f.state.value,
  error: problem(f),
  onChange: (e: { currentTarget: { value: string } }) => f.handleChange(e.currentTarget.value),
});

export const problem = (f: { state: { meta: { errors: unknown[] } } }) =>
  (f.state.meta.errors.find(Boolean) as string | undefined) ?? undefined;
