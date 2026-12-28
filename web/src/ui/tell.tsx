import { notifications } from '@mantine/notifications';
import { copyText } from '../lib/browser';

/** Say what happened, with a way to undo it when there is one. */
export function tell(message: string, undo?: () => void, label = 'Undo') {
  const id = notifications.show({
    withCloseButton: false,
    withBorder: false,
    autoClose: label !== 'Undo' ? false : undo ? 8000 : 4000,
    icon: null,
    classNames: { root: 'before:hidden! bg-ink! rounded-[10px]! px-[18px]! py-1! min-h-12', description: 'text-panel! text-[15px]!' },
    message: (
      <span className="flex min-h-10 items-center gap-3 font-semibold [overflow-wrap:anywhere]">
        {message}
        {undo && (
          <button
            type="button"
            className="min-h-10 px-1 font-bold underline"
            onClick={() => {
              notifications.hide(id);
              undo();
            }}
          >
            {label}
          </button>
        )}
      </span>
    ),
  });
}

export const copy = async (text: string, what = text) =>
  tell((await copyText(text)) ? `Copied ${what}` : 'Your browser didn’t allow copying. Select the text and copy it.');
