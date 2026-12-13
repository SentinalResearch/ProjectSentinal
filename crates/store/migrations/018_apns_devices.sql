-- 4.N: iPhone app devices reached through APNs sit beside browser
-- subscriptions. For an APNs row, `endpoint` holds the device token and the
-- Web Push key columns are empty.
ALTER TABLE push_subscriptions ADD COLUMN provider TEXT NOT NULL DEFAULT 'WEB_PUSH';
