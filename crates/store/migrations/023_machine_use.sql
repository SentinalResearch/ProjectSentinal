-- J4 (docs/JOB_QUEUE_J3_J5_DESIGN.md): "I'm using this". One row, written the
-- first time the owner takes this Machine or chooses what that does.
CREATE TABLE machine_use (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    settings TEXT NOT NULL,
    in_use TEXT
);
