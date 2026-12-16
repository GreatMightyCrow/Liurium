-- Marks the posts the user wrote in a project on this computer (M5-014). `project.db`
-- travels with its folder, so a post in it cannot prove by itself who wrote it.
ALTER TABLE projects ADD COLUMN user_key TEXT;
