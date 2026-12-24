CREATE TABLE files (id TEXT PRIMARY KEY, company TEXT NOT NULL, project TEXT NOT NULL, sha256 TEXT NOT NULL,
  size INTEGER NOT NULL, type TEXT NOT NULL, name TEXT NOT NULL, nonce BLOB NOT NULL, created INTEGER NOT NULL,
  deleted INTEGER);
CREATE INDEX files_company ON files(company);
CREATE TABLE bundles (doc TEXT PRIMARY KEY, site TEXT NOT NULL, project TEXT NOT NULL, lot INTEGER NOT NULL,
  kind TEXT NOT NULL, note TEXT NOT NULL, manifest TEXT NOT NULL, company TEXT NOT NULL, created INTEGER NOT NULL);
CREATE TABLE bundle_files (doc TEXT NOT NULL REFERENCES bundles(doc), file TEXT NOT NULL REFERENCES files(id),
  position INTEGER NOT NULL, PRIMARY KEY (doc, file));
CREATE INDEX bundle_files_file ON bundle_files(file);
DROP TABLE documents;
