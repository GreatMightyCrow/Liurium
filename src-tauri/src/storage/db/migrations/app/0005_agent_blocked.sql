-- Files and folders the user keeps from agents' sessions (M5-007, Agent Threat Model).
-- Kept here and not in project.db, where a copied project or an agent could change them.
-- No link to `projects`: a project taken off the list and added again stays as private.
CREATE TABLE agent_blocked (
    project TEXT NOT NULL,
    -- Below the project's folder, with forward slashes.
    path TEXT NOT NULL,
    PRIMARY KEY (project, path)
) STRICT;
