-- Why a Command failed (6.6): one JSON value, removed with its Command.
ALTER TABLE commands ADD COLUMN failure_json TEXT;
