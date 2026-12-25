-- Add role column for server-enforced read-only viewer accounts.
ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'admin';
