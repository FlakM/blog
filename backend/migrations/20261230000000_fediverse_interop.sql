ALTER TABLE blog_posts
ADD COLUMN language VARCHAR;

ALTER TABLE fediverse_actors
ADD COLUMN emojis JSONB NOT NULL DEFAULT '{}',
ADD COLUMN announced_profile VARCHAR;

ALTER TABLE fediverse_followers
ADD COLUMN follow_activity_id VARCHAR;

ALTER TABLE fediverse_replies
ADD COLUMN summary TEXT,
ADD COLUMN language VARCHAR,
ADD COLUMN emojis JSONB NOT NULL DEFAULT '{}',
ADD COLUMN attachments JSONB NOT NULL DEFAULT '[]';
