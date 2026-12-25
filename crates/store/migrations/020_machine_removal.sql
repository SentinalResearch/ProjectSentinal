-- The owner deleted a revoked Machine. Its row stays, emptied, only so that its
-- old credential is still answered with "revoked"; no list shows it.
ALTER TABLE registry_machines ADD COLUMN removed_at INTEGER;
