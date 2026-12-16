-- What agents outside Liurium and the user write to each other, and what agents changed
-- (M5-014, ADR-0026). Both name a task by its id and by its title at that time, without
-- a foreign key, so they stay readable when the task is deleted for good. `user_key` is
-- empty for an agent's post; for a user's it is the key of the computer it was written
-- on, because this file can come from anywhere and a name alone proves nothing.
CREATE TABLE posts (
    id INTEGER PRIMARY KEY,
    at_ms INTEGER NOT NULL,
    user_key TEXT,
    writer TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('comment', 'review', 'handover')),
    text TEXT NOT NULL,
    task_id TEXT,
    task_title TEXT
) STRICT;

CREATE INDEX posts_by_task ON posts (task_id, id);

CREATE TABLE agent_changes (
    id INTEGER PRIMARY KEY,
    at_ms INTEGER NOT NULL,
    agent TEXT NOT NULL,
    what TEXT NOT NULL,
    task_id TEXT,
    subject TEXT NOT NULL,
    target TEXT
) STRICT;
