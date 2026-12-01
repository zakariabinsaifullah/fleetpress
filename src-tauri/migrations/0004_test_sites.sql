-- Phase 10.6: a site can be a "test site", updated first so a bad update shows there
-- before it reaches the other sites.
ALTER TABLE sites ADD COLUMN is_test_site INTEGER NOT NULL DEFAULT 0;
