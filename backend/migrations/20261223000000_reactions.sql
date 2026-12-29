ALTER TABLE blog_post_likes
ADD COLUMN reaction VARCHAR(16) NOT NULL DEFAULT 'heart',
ADD COLUMN count INTEGER NOT NULL DEFAULT 1 CHECK (count > 0);

ALTER TABLE blog_post_likes
DROP CONSTRAINT IF EXISTS blog_post_likes_post_slug_user_ip_hash_hour_bucket_key;

ALTER TABLE blog_post_likes
ADD CONSTRAINT blog_post_likes_smash_key
UNIQUE (post_slug, user_ip_hash, hour_bucket, reaction);
