-- OAuth users (Bluesky sign-in) have no password or PDS keypair.
-- Make these columns nullable so create_oauth doesn't violate NOT NULL.
ALTER TABLE users ALTER COLUMN password_hash DROP NOT NULL;
ALTER TABLE users ALTER COLUMN public_key DROP NOT NULL;
