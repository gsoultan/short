import { useQuery } from '@connectrpc/connect-query';
import { methods } from '../api';

const HOUR = 60 * 60 * 1000;

/** Whether there is a newer version. Only an administrator may ask. */
export const useUpdate = (enabled: boolean) =>
  useQuery(methods.getVersion, {}, { enabled, staleTime: HOUR, refetchInterval: HOUR }).data?.isNewer ?? false;
