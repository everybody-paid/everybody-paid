CREATE TABLE companies (id TEXT PRIMARY KEY, name TEXT NOT NULL, street TEXT NOT NULL, postcode TEXT NOT NULL,
  city TEXT NOT NULL, country TEXT NOT NULL, reg_number TEXT NOT NULL, register TEXT NOT NULL DEFAULT '',
  account TEXT UNIQUE, version INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL, deleted INTEGER);
CREATE TABLE members (company TEXT NOT NULL REFERENCES companies(id), user TEXT NOT NULL REFERENCES users(id),
  role TEXT NOT NULL, PRIMARY KEY (company, user));
CREATE INDEX members_user ON members(user);
CREATE TABLE invitations (id TEXT PRIMARY KEY, token_hash TEXT NOT NULL UNIQUE, kind TEXT NOT NULL,
  email TEXT NOT NULL, company TEXT NOT NULL, project TEXT, role TEXT NOT NULL, draft TEXT,
  message TEXT NOT NULL DEFAULT '', state TEXT NOT NULL, by TEXT NOT NULL, created INTEGER NOT NULL,
  expires INTEGER NOT NULL, accepted_company TEXT, resent_day INTEGER NOT NULL DEFAULT 0,
  resends INTEGER NOT NULL DEFAULT 0);
CREATE INDEX invitations_email ON invitations(email);
CREATE INDEX invitations_project ON invitations(project);
