-- J2 (docs/JOB_QUEUE_DESIGN.md): this Machine's Jobs. AUTOINCREMENT, so the ID
-- of a removed Job is never given to another. `position` orders waiting Jobs.
CREATE TABLE jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    position INTEGER NOT NULL,
    state TEXT NOT NULL,
    json TEXT NOT NULL
);
