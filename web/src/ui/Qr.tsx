import { Button, Group, Loader, Modal } from '@mantine/core';
import { useQuery } from '@connectrpc/connect-query';
import { explain, methods } from '../api';
import { download } from '../lib/browser';
import { Icon } from './icons';
import { tell } from './tell';

export interface QrOf {
  host: string;
  code: string;
}

export const saveQr = (svg: string, code: string) => {
  download(`${code}.svg`, 'image/svg+xml', svg);
  tell(`Downloaded ${code}.svg`);
};

export const svgUrl = (svg: string) => `data:image/svg+xml,${encodeURIComponent(svg)}`;

/** The QR code of a short link, over the page. */
export function QrModal({ of, onClose }: { of?: QrOf; onClose: () => void }) {
  const qr = useQuery(methods.getQrCode, { host: of?.host, code: of?.code }, { enabled: !!of, staleTime: Number.POSITIVE_INFINITY });
  const name = of && `${of.host}/${of.code}`;
  return (
    <Modal.Root opened={!!of} onClose={onClose} size={380} centered>
      <Modal.Overlay />
      <Modal.Content aria-label="QR code" radius="card">
        <Modal.Body p={24}>
      <div className="flex flex-col items-center gap-[18px]">
        <div className="grid size-[260px] place-items-center rounded bg-white">
          {qr.data ? (
            <img src={svgUrl(qr.data.svg)} width={260} height={260} alt={`QR code for ${name}`} className="rounded" />
          ) : qr.error ? (
            <p className="p-4 text-center text-[#991b1b]">{explain(qr.error).message}</p>
          ) : (
            <Loader aria-label="Loading" />
          )}
        </div>
        <span className="code text-xl text-pri">{name}</span>
        <Group gap={10} w="100%">
          <Button
            flex={1}
            data-autofocus
            leftSection={<Icon name="download" />}
            disabled={!qr.data}
            onClick={() => qr.data && of && saveQr(qr.data.svg, of.code)}
          >
            Download SVG
          </Button>
          <Button variant="default" onClick={onClose}>
            Close
          </Button>
        </Group>
      </div>
        </Modal.Body>
      </Modal.Content>
    </Modal.Root>
  );
}
