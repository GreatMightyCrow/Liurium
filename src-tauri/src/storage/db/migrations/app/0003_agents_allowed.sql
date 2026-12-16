-- Whether agents outside Liurium may work with the project (M5-012, ADR-0026). Kept here
-- and not in project.db, so a project from elsewhere cannot bring it switched on.
ALTER TABLE projects ADD COLUMN agents_allowed INTEGER NOT NULL DEFAULT 0
    CHECK (agents_allowed IN (0, 1));
