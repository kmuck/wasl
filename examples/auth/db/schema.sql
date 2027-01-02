-- The database of examples/auth: one table of users, whose passwords are bcrypt
-- hashes made by pgcrypto. Load it with `psql -d auth -f db/schema.sql`.
CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE TABLE IF NOT EXISTS users (
  id serial PRIMARY KEY,
  email text UNIQUE NOT NULL,
  name text NOT NULL,
  password_hash text NOT NULL
);

INSERT INTO users (email, name, password_hash) VALUES
  ('ada@example.com', 'Ada Lovelace', crypt('analytical-engine', gen_salt('bf'))),
  ('alan@example.com', 'Alan Turing', crypt('enigma', gen_salt('bf')))
ON CONFLICT (email) DO NOTHING;
