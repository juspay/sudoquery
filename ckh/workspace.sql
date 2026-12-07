-- ============================================================================
-- ClickHouse schema of one workspace, created by dashboard-server when the
-- workspace is created (src/provisioning.rs) and dropped with the workspace.
-- Each workspace gets its own database, named after the workspace slug, fed from
-- the workspace's own Kafka topic. There are no shared tables.
--
-- Source of truth for the wire format: CanonicalEvent in
-- crates/canonical-event. The struct is #[skip_serializing_none], so optional
-- fields are absent from Kafka messages and land on each column type's
-- natural default ('' for String, NULL for Nullable, zero UUID for UUID).
--
-- The fact tables hold every field of the wire format under its wire name
-- (id, name, ...), except occured_at, misspelled on the wire, which they
-- store as occurred_at. Their views are SELECT * with that one rename, so a
-- new column of kafka_events must also be added to both fact tables, or
-- creating the views fails. inserted_at, updated_at and is_deleted are not
-- on the wire and come from their DEFAULTs. properties and system_properties are open JSON columns,
-- e.g. properties.plan.:String or system_properties.geo.country.:String.
--
-- Placeholders, filled in by dashboard-server:
--   {database}        workspace slug, also the database name
--   {workspace_id}      workspace slug, as stored in the workspace_id column
--   {topic}           the workspace's Kafka topic
--   {kafka_brokers}   broker list as seen from ClickHouse
--   {consumer_group}  ClickHouse's consumer group for the topic
--
-- Every statement must stay idempotent (IF NOT EXISTS): a failed workspace
-- creation is cleaned up and a retried one runs the whole file again.
-- Statements are separated by semicolons, so comments must not contain one.
--
-- Requires ClickHouse 24.8+ (JSON column type, .:Type path accessors).
-- ============================================================================

CREATE DATABASE IF NOT EXISTS `{database}`;

-- Fact table, event-name-centric sort.
CREATE TABLE IF NOT EXISTS `{database}`.events
(
    `envelop_version`   LowCardinality(String),
    `id`                UUID,
    `name`              LowCardinality(String),
    `occurred_at`       DateTime64(3),
    `arrived_at`        Nullable(DateTime64(3))    DEFAULT NULL,
    `org_id`            LowCardinality(String)     DEFAULT '',
    `workspace_id`      LowCardinality(String),
    `session_id`        String                     DEFAULT '',
    `anon_id`           String,
    `actor_id`          String                     DEFAULT '',
    `source`            LowCardinality(String)     DEFAULT '',
    `correlation_id`    String                     DEFAULT '',
    `trace_id`          String                     DEFAULT '',
    `authenticated`     Nullable(Bool)             DEFAULT NULL,
    `properties`        JSON,
    `system_properties` JSON,
    `inserted_at`       DateTime                   DEFAULT now(),
    `updated_at`        DateTime                   DEFAULT now(),
    `is_deleted`        UInt8                      DEFAULT 0
)
ENGINE = ReplacingMergeTree(updated_at, is_deleted)
PARTITION BY toYYYYMM(occurred_at)
ORDER BY (workspace_id, name, occurred_at, id)
SETTINGS index_granularity = 8192;

-- Fact table, actor-centric sort (same columns, differs only in ORDER BY).
CREATE TABLE IF NOT EXISTS `{database}`.user_events
(
    `envelop_version`   LowCardinality(String),
    `id`                UUID,
    `name`              LowCardinality(String),
    `occurred_at`       DateTime64(3),
    `arrived_at`        Nullable(DateTime64(3))    DEFAULT NULL,
    `org_id`            LowCardinality(String)     DEFAULT '',
    `workspace_id`      LowCardinality(String),
    `session_id`        String                     DEFAULT '',
    `anon_id`           String,
    `actor_id`          String                     DEFAULT '',
    `source`            LowCardinality(String)     DEFAULT '',
    `correlation_id`    String                     DEFAULT '',
    `trace_id`          String                     DEFAULT '',
    `authenticated`     Nullable(Bool)             DEFAULT NULL,
    `properties`        JSON,
    `system_properties` JSON,
    `inserted_at`       DateTime                   DEFAULT now(),
    `updated_at`        DateTime                   DEFAULT now(),
    `is_deleted`        UInt8                      DEFAULT 0
)
ENGINE = ReplacingMergeTree(updated_at, is_deleted)
PARTITION BY toYYYYMM(occurred_at)
ORDER BY (workspace_id, actor_id, occurred_at, id)
SETTINGS index_granularity = 8192;

-- Property catalog: every (event, property, type) the workspace has sent,
-- derived from events by event_schema_catalog_mv. `type` is the ClickHouse
-- type of the stored JSON path (String, Int64, Float64, ...), the type
-- `properties.<path>.:<Type>` reads, so a path stored with several types has
-- one row per type. event_name is events.name.
CREATE TABLE IF NOT EXISTS `{database}`.event_schema_catalog
(
    `workspace_id` LowCardinality(String),
    `event_name` String,
    `property`   String,
    `type`       String
)
ENGINE = ReplacingMergeTree()
ORDER BY (workspace_id, event_name, property, type);

-- Kafka engine table for the workspace topic (no DEFAULT expressions allowed).
-- Column names mirror the serialized CanonicalEvent JSON keys exactly
-- (JSONEachRow maps by name), occured_at included: messages already in the
-- topic carry it, and a replay must read their timestamp.
-- chrono serializes DateTime<Utc> as RFC3339, which best_effort parses, and
-- unknown fields are skipped so new CanonicalEvent fields never break ingestion.
-- Kafka tables cannot be ALTERed: a new field means dropping and recreating
-- this table (the same consumer group keeps its offsets) after adding the
-- column to both fact tables.
CREATE TABLE IF NOT EXISTS `{database}`.kafka_events
(
    `envelop_version`   LowCardinality(String),
    `id`                UUID,
    `name`              LowCardinality(String),
    `occured_at`        DateTime64(3),
    `arrived_at`        Nullable(DateTime64(3)),
    `org_id`            LowCardinality(String),
    `workspace_id`      LowCardinality(String),
    `session_id`        String,
    `anon_id`           String,
    `actor_id`          String,
    `source`            LowCardinality(String),
    `correlation_id`    String,
    `trace_id`          String,
    `authenticated`     Nullable(Bool),
    `properties`        JSON,
    `system_properties` JSON
)
ENGINE = Kafka
SETTINGS
    kafka_broker_list          = '{kafka_brokers}',
    kafka_topic_list           = '{topic}',
    kafka_group_name           = '{consumer_group}',
    kafka_format               = 'JSONEachRow',
    kafka_skip_broken_messages = 100,
    date_time_input_format     = 'best_effort',
    input_format_skip_unknown_fields = 1;

-- The WHERE clauses keep another workspace's events out even if one reaches
-- this topic.
CREATE MATERIALIZED VIEW IF NOT EXISTS `{database}`.events_mv
TO `{database}`.events
AS
SELECT * EXCEPT (occured_at), occured_at AS occurred_at
FROM `{database}`.kafka_events
WHERE workspace_id = '{workspace_id}';

CREATE MATERIALIZED VIEW IF NOT EXISTS `{database}`.user_events_mv
TO `{database}`.user_events
AS
SELECT * EXCEPT (occured_at), occured_at AS occurred_at
FROM `{database}`.kafka_events
WHERE workspace_id = '{workspace_id}';

CREATE MATERIALIZED VIEW IF NOT EXISTS `{database}`.event_schema_catalog_mv
TO `{database}`.event_schema_catalog
AS
SELECT
    workspace_id,
    name AS event_name,
    property,
    type
FROM `{database}`.events
ARRAY JOIN
    mapKeys(JSONAllPathsWithTypes(properties))   AS property,
    mapValues(JSONAllPathsWithTypes(properties)) AS type
GROUP BY workspace_id, event_name, property, type;
