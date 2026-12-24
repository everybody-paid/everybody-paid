/** A project from the service and its figures from the chain, both kept for a building site with bad reception. */
import { projects } from '../api';
import type { Project } from '../api/types';
import { readSnapshot } from '../chain/chain';
import { supportsChainPay } from '../chain/pay';
import type { Snapshot } from '../chain/types';
import { type Loaded, useLoad } from '../state/load';
import { useSession } from '../state/session';

export interface ProjectView {
  project: Loaded<Project>;
  chain: Loaded<Snapshot>;
  /** Company names by account address. */
  names: Record<string, string>;
  account: string | undefined;
  isClient: boolean;
  reload: () => void;
}

export function useProject(id: string): ProjectView {
  const { company } = useSession();
  const project = useLoad(`project.${id}`, () => projects.get(id), 30_000);
  const site = project.data?.site ?? undefined;
  const chain = useLoad(site ? `chain.${site}` : undefined, () => readSnapshot(site!), 10_000);
  const parties = project.data?.parties ?? [];
  const names = Object.fromEntries(parties.filter((p) => p.account).map((p) => [p.account!, p.name]));
  const account = company?.account ?? undefined;
  const isClient = parties.some((p) => p.companyId === company?.id && p.roles.includes('client'));
  return { project, chain, names, account, isClient, reload: () => (void project.reload(), void chain.reload()) };
}

/** Applications for payment, only where the site's contract can pay a chain. */
export function useChainPay(id: string, site: string | undefined) {
  const can = useLoad(site ? `v3.${site}` : undefined, () => supportsChainPay(site!));
  const on = can.data === true;
  const applications = useLoad(on ? `applications.${id}` : undefined, () => projects.applications(id), 10_000);
  return { on, applications };
}
