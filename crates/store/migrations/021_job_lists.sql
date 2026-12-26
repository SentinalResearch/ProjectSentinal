-- J3 (docs/JOB_QUEUE_J3_J5_DESIGN.md): the lists of Jobs the owner approved.
-- The newest is the one that counts.
CREATE TABLE job_lists (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    json TEXT NOT NULL
);
-- One row, written the first time the owner uses "hands off".
CREATE TABLE job_queue (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    hands_off INTEGER NOT NULL
);
