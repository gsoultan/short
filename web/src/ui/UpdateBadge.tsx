import { useQuery } from '@connectrpc/connect-query';
import { methods } from '../api';

const HOUR = 60 * 60 * 1000;

/** Beside Settings, when there is a newer version. Only for the admin. */
export function UpdateBadge() {
  const version = useQuery(methods.getVersion, {}, { staleTime: HOUR, refetchInterval: HOUR }).data;
  if (!version?.isNewer) return null;
  return <span className="ml-auto rounded-full bg-tint px-2 text-[13px] font-semibold text-tintink">Update</span>;
}
