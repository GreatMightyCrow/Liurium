-- Whether a mention in the chat room wakes a connected agent in its own program (M5-020).
-- Kept here and not in project.db, like `agents_allowed`, so a project from elsewhere
-- cannot bring it switched on.
ALTER TABLE projects ADD COLUMN wake_agents INTEGER NOT NULL DEFAULT 0
    CHECK (wake_agents IN (0, 1));
