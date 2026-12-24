-- A code belongs to the address it was asked for and to where it was asked from, so that somebody else's
-- requests and guesses cannot take the owner's code away. Codes live ten minutes: nothing to carry over.
DROP TABLE codes;
CREATE TABLE codes (email TEXT NOT NULL, origin TEXT NOT NULL, hash TEXT NOT NULL, expires INTEGER NOT NULL,
  hour INTEGER NOT NULL, sent_in_hour INTEGER NOT NULL, PRIMARY KEY (email, origin));
CREATE TABLE guesses (email TEXT NOT NULL, origin TEXT NOT NULL, hour INTEGER NOT NULL,
  wrong INTEGER NOT NULL, PRIMARY KEY (email, origin, hour));
