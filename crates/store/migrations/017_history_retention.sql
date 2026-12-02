-- X16: the age limit deletes a finished Session's Events and Commands, old
-- minute metrics and old control notification decisions. These indexes keep
-- those deletes (and per-Session reads) from scanning whole tables.
CREATE INDEX events_session ON events(session_id, id);
CREATE INDEX commands_session ON commands(session_id, id);
CREATE INDEX metrics_minute_at ON metrics_minute(minute_at);
CREATE INDEX metrics_minute_session ON metrics_minute(session_id);
CREATE INDEX control_notification_intents_created ON control_notification_intents(created_at);
CREATE INDEX push_deliveries_intent ON push_deliveries(control_intent_id);
