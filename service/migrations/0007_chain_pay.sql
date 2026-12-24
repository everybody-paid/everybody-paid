CREATE TABLE applications (site TEXT NOT NULL, lot INTEGER NOT NULL, number INTEGER NOT NULL,
  digest TEXT NOT NULL, state TEXT NOT NULL, json TEXT NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (site, lot, number, digest));
CREATE INDEX applications_digest ON applications(site, digest);
CREATE TABLE push (endpoint TEXT PRIMARY KEY, user TEXT NOT NULL, created INTEGER NOT NULL);
CREATE INDEX push_user ON push(user);
