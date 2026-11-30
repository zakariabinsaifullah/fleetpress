-- Lets a run log line be shown in the user's language.
-- `key` names the message (translated under `runLog.<key>` in the app) and `params` holds
-- its values. `message` stays as the English text, used as a fallback and in reports.
ALTER TABLE run_logs ADD COLUMN key TEXT;
ALTER TABLE run_logs ADD COLUMN params TEXT; -- (json)
