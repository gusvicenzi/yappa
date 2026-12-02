-- Archived conversations are hidden from the sidebar's main list but still
-- count toward progress. NULL = not archived. Archiving ends the session.
ALTER TABLE sessions ADD COLUMN archived_at TEXT;
