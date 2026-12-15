-- Until version 4, `#` in a link's text counted as a tag, so `[[#Heading]]` gave the
-- tag "Heading" (M5-010). Forgetting the notes makes the next walk read every note
-- once. The search index does not go with them, and its rows use the notes' row ids.
DELETE FROM search;
DELETE FROM notes;
