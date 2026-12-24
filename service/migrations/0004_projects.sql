CREATE TABLE projects (id TEXT PRIMARY KEY, client TEXT NOT NULL REFERENCES companies(id), name TEXT NOT NULL,
  site_address TEXT NOT NULL DEFAULT '', site TEXT UNIQUE, periods TEXT NOT NULL, min_own INTEGER NOT NULL,
  agreement_doc TEXT NOT NULL DEFAULT '', version INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL);
CREATE TABLE project_parties (project TEXT NOT NULL REFERENCES projects(id), company TEXT NOT NULL,
  role TEXT NOT NULL, position INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (project, company, role));
CREATE INDEX parties_company ON project_parties(company);
CREATE TABLE lot_drafts (id TEXT PRIMARY KEY, project TEXT NOT NULL REFERENCES projects(id), parent INTEGER,
  json TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL);
CREATE INDEX drafts_project ON lot_drafts(project);
CREATE TABLE lots_meta (site TEXT NOT NULL, lot INTEGER NOT NULL, label TEXT NOT NULL, draft TEXT,
  PRIMARY KEY (site, lot));
