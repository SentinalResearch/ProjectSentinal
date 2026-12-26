-- J3.3 (docs/JOB_QUEUE_J3_J5_DESIGN.md): when this Machine writes to the owner
-- about its Jobs, and what it has said. One row, written with the first of both.
CREATE TABLE job_messages (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    settings TEXT NOT NULL,
    said TEXT NOT NULL
);
