-- The SQLite twin of migrations_google/0002_hand_back.sql.
ALTER TABLE google_pending ADD COLUMN hand_back TEXT;
ALTER TABLE google_pending ADD COLUMN finish_hash BLOB;
