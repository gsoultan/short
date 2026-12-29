import { Combobox, Modal, TextInput, UnstyledButton, useCombobox } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { useDebouncedValue, useDisclosure, useHotkeys } from '@mantine/hooks';
import { keepPreviousData } from '@tanstack/react-query';
import { useNavigate } from '@tanstack/react-router';
import { useState } from 'react';
import { methods } from '../api';
import { bare, plural } from '../lib/format';
import { Icon } from './icons';
import { Name } from './parts';
import { groupsFor, SETTINGS } from './places';

const KEYS = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘ K' : 'Ctrl K';

/** Finds links and pages from anywhere in the app. */
export function Search({ isAdmin }: { isAdmin?: boolean }) {
  const [open, { open: show, close }] = useDisclosure();
  // Works while typing in a field too.
  useHotkeys([['mod+K', show]], []);
  return (
    <>
      <UnstyledButton
        onClick={show}
        aria-haspopup="dialog"
        aria-keyshortcuts="Control+K Meta+K"
        className="flex! size-10 items-center justify-center gap-2.5 rounded-[10px]! text-[15px]! text-mut! hover:bg-soft sm:w-[min(400px,40vw)] sm:justify-start sm:bg-soft sm:px-3 sm:hover:bg-line"
      >
        <Icon name="search" size={18} />
        <span className="sr-only flex-1 sm:not-sr-only">Search links and pages</span>
        <kbd aria-hidden className="hidden rounded-md bg-panel px-1.5 py-0.5 font-sans text-xs font-medium sm:block">
          {KEYS}
        </kbd>
      </UnstyledButton>
      <Modal
        opened={open}
        onClose={close}
        withCloseButton={false}
        centered={false}
        yOffset="10vh"
        size={600}
        padding={0}
        attributes={{ content: { 'aria-label': 'Search' } }}
        transitionProps={{ transition: 'fade', duration: 120 }}
      >
        <Finder isAdmin={isAdmin} close={close} />
      </Modal>
    </>
  );
}

function Finder({ isAdmin, close }: { isAdmin?: boolean; close: () => void }) {
  const navigate = useNavigate();
  const [typed, setTyped] = useState('');
  const [query] = useDebouncedValue(typed.trim(), 200);
  // The list is always there, so the key that would close it closes the search.
  const list = useCombobox({ opened: true, onDropdownClose: close });
  const links = useQuery(
    methods.listLinks,
    { query, status: '', sort: '', limit: 6, cursor: '' },
    { placeholderData: keepPreviousData, meta: { passing: true } },
  );
  const found = links.data?.links ?? [];
  const word = typed.trim().toLowerCase();
  const pages = [...groupsFor(isAdmin).flatMap((g) => g.places), SETTINGS].filter((p) => p.name.toLowerCase().includes(word));

  const go = (to: string) => {
    close();
    if (to === 'all') void navigate({ to: '/app', search: { q: typed.trim() } });
    else if (to.startsWith('/')) void navigate({ to });
    else void navigate({ to: '/app/links/$id', params: { id: to } });
  };
  const option =
    'flex min-h-11 items-center gap-3 rounded-[9px] px-3 py-2 data-combobox-selected:bg-soft! data-combobox-selected:text-ink!';

  return (
    <Combobox store={list} onOptionSubmit={go}>
      <Combobox.EventsTarget withExpandedAttribute>
        <TextInput
          role="combobox"
          autoFocus
          data-autofocus
          variant="unstyled"
          aria-label="Search"
          placeholder="Search links and pages"
          autoComplete="off"
          autoCapitalize="none"
          leftSection={<Icon name="search" />}
          leftSectionWidth={52}
          styles={{ input: { '--input-height': '56px', paddingInlineStart: 52 } as object }}
          value={typed}
          onChange={(e) => {
            setTyped(e.currentTarget.value);
            list.resetSelectedOption();
          }}
        />
      </Combobox.EventsTarget>
      <Combobox.Options aria-label="Results" className="max-h-[min(420px,60dvh)] overflow-y-auto border-t border-line p-2!">
        {found.length > 0 && (
          <Combobox.Group label={query ? 'Links' : 'Newest links'}>
            {found.map((l) => (
              <Combobox.Option key={String(l.id)} value={String(l.id)} className={option}>
                <span className="min-w-0 flex-1">
                  <span className="block truncate">
                    <Name of={l} />
                  </span>
                  <span className="block truncate text-sm text-mut">{bare(l.url)}</span>
                </span>
                <span className="text-sm whitespace-nowrap text-mut">{plural(l.clicks, 'click')}</span>
              </Combobox.Option>
            ))}
          </Combobox.Group>
        )}
        {word && links.data?.next && (
          <Combobox.Option value="all" className={option}>
            <Icon name="links" size={18} />
            See every link that matches “{typed.trim()}”
          </Combobox.Option>
        )}
        {pages.length > 0 && (
          <Combobox.Group label="Pages">
            {pages.map((p) => (
              <Combobox.Option key={p.to} value={p.to} className={option}>
                <span className="text-mut">
                  <Icon name={p.icon} size={18} />
                </span>
                {p.name}
              </Combobox.Option>
            ))}
          </Combobox.Group>
        )}
        {links.fetchStatus === 'paused' && <Combobox.Empty>You’re offline, so only pages can be found.</Combobox.Empty>}
        {!found.length && !pages.length && links.isSuccess && !links.isPlaceholderData && (
          <Combobox.Empty>No link or page matches “{typed.trim()}”.</Combobox.Empty>
        )}
      </Combobox.Options>
    </Combobox>
  );
}
