-- What agents change in notes stands in the same list (M5-015). `subject` is then the
-- note's path and `target` where it was moved to. `kept` names the copy of the old text
-- below `.liurium/agent`, such as 20261217T150000Z/3.
ALTER TABLE agent_changes ADD COLUMN kept TEXT;
