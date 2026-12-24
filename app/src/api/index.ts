/** One function for each route the app uses. */
import { call } from './http';
import type * as T from './types';

const id = encodeURIComponent;
type Sent = { id: string };

export const auth = {
  code: (email: string) => call<void>('POST', '/v1/auth/code', { email }),
  verify: (email: string, code: string, invitation?: string) => call<{ isNew: boolean }>('POST', '/v1/auth/verify', { email, code, invitation }),
  options: () => call<{ challengeId: string; challenge: string; rpId: string }>('POST', '/v1/auth/passkey/options', {}),
  passkey: (body: Record<string, string>) => call<unknown>('POST', '/v1/auth/passkey/verify', body),
  logout: () => call<void>('POST', '/v1/auth/logout', {}),
};

export const me = {
  get: () => call<T.Me>('GET', '/v1/me'),
  rename: (name: string) => call<void>('PATCH', '/v1/me', { name }),
  addPasskey: (body: { credentialId: string; publicKey: string; label: string; companyId: string }) =>
    call<{ id: string; state: string }>('POST', '/v1/me/passkeys', body),
  removePasskey: (key: string) => call<void>('DELETE', `/v1/me/passkeys/${id(key)}`),
  endSession: (session: string) => call<void>('DELETE', `/v1/me/sessions/${id(session)}`),
  remove: () => call<void>('DELETE', '/v1/me'),
  notifications: () => call<{ reminders: boolean; activity: boolean }>('GET', '/v1/me/notifications'),
  setNotifications: (body: { reminders: boolean; activity: boolean }) => call<unknown>('PUT', '/v1/me/notifications', body),
  calendar: () => call<{ url: string }>('POST', '/v1/me/calendar', {}),
};

export const companies = {
  create: (body: T.CompanyFields) => call<Sent>('POST', '/v1/companies', body),
  get: (company: string) => call<T.Company>('GET', `/v1/companies/${id(company)}`),
  update: (company: string, body: T.CompanyFields & { version: number }) => call<unknown>('PATCH', `/v1/companies/${id(company)}`, body),
  setAccount: (company: string, body: { account: string; credentialId: string; publicKey: string; tx: string }) =>
    call<unknown>('POST', `/v1/companies/${id(company)}/account`, body),
  invite: (company: string, email: string, role: T.CompanyRole) =>
    call<{ id: string; url?: string }>('POST', `/v1/companies/${id(company)}/members`, { email, role }),
  setRole: (company: string, user: string, role: T.CompanyRole) =>
    call<unknown>('PATCH', `/v1/companies/${id(company)}/members/${id(user)}`, { role }),
  removeMember: (company: string, user: string) => call<unknown>('DELETE', `/v1/companies/${id(company)}/members/${id(user)}`),
  approveDevice: (company: string, passkey: string) =>
    call<unknown>('POST', `/v1/companies/${id(company)}/devices/${id(passkey)}/approve`, {}),
  addSigner: (company: string, body: { passkeyId: string; ruleId: number; tx: string }) =>
    call<unknown>('POST', `/v1/companies/${id(company)}/signers`, body),
  testMoney: (company: string) => call<{ hash: string }>('POST', `/v1/companies/${id(company)}/test-money`, {}),
};

export const projects = {
  list: (after?: string) => call<T.Page<T.Project>>('GET', `/v1/projects?limit=50${after ? `&after=${id(after)}` : ''}`),
  get: (project: string) => call<T.Project>('GET', `/v1/projects/${id(project)}`),
  create: (companyId: string, name: string) => call<{ id: string; version: number }>('POST', '/v1/projects', { companyId, name }),
  update: (project: string, body: Record<string, unknown>) => call<unknown>('PATCH', `/v1/projects/${id(project)}`, body),
  preview: (body: { periods: T.Periods; adjudicators: number; minOwnPct?: number; lot: Pick<T.LotBody, 'defectsDays' | 'longStop' | 'ratePct' | 'firstPct'> }) =>
    call<T.Preview>('POST', '/v1/preview', body),
  opened: (project: string, site: string, tx: string) => call<unknown>('POST', `/v1/projects/${id(project)}/opened`, { site, tx }),
  draft: (project: string, body: T.LotBody) => call<{ draftId: string }>('POST', `/v1/projects/${id(project)}/lots`, body),
  updateDraft: (project: string, draft: string, body: T.LotBody) => call<unknown>('PATCH', `/v1/projects/${id(project)}/lots/${id(draft)}`, body),
  deleteDraft: (project: string, draft: string) => call<void>('DELETE', `/v1/projects/${id(project)}/lots/${id(draft)}`),
  sent: (project: string, draft: string, lot: number, tx: string) =>
    call<unknown>('POST', `/v1/projects/${id(project)}/lots/${id(draft)}/sent`, { lot, tx }),
  applications: (project: string) =>
    call<{ items: T.Application[] } | T.Application[]>('GET', `/v1/projects/${id(project)}/applications`)
      .then((a) => (Array.isArray(a) ? a : a.items)),
  invite: (project: string, body: { email: string; role: 'contractor' | 'certifier' | 'adjudicator'; message?: string; draftId?: string }) =>
    call<{ id: string; url: string }>('POST', `/v1/projects/${id(project)}/invitations`, body),
};

export const invitations = {
  get: (token: string) => call<T.Invitation>('GET', `/v1/invitations/${id(token)}`),
  accept: (token: string, companyId?: string) => call<unknown>('POST', `/v1/invitations/${id(token)}/accept`, { companyId }),
  decline: (token: string) => call<void>('POST', `/v1/invitations/${id(token)}/decline`, {}),
};

export const inbox = (company: string) => call<T.Page<T.InboxItem> | { items: T.InboxItem[] }>('GET', `/v1/inbox?companyId=${id(company)}`);

export const files = {
  upload: (project: string, file: Blob, name: string) =>
    call<T.FileRef>('POST', `/v1/files?projectId=${id(project)}`, file, { 'content-type': file.type, 'x-file-name': id(name) }),
  url: (file: string) => `/v1/files/${id(file)}`,
  bundle: (body: { projectId: string; lot: number; kind: string; note: string; fileIds: string[]; lines?: T.TradeLine[]; reasons?: Record<string, string> }) =>
    call<{ doc: string }>('POST', '/v1/bundles', body),
  get: (doc: string) => call<T.Bundle>('GET', `/v1/bundles/${id(doc)}`),
};

export const chainRoutes = {
  submissions: (site: string) => call<T.Page<T.Submission>>('GET', `/v1/submissions?site=${id(site)}`),
  submission: (hash: string) => call<T.Submission>('GET', `/v1/submissions/${id(hash)}`),
  check: (statement: unknown) => call<{ ok: boolean; lines: string[] }>('POST', '/v1/check', statement),
  status: () => call<T.Status>('GET', '/v1/status'),
};
