CREATE TABLE email_subscribers (
    email VARCHAR(254) PRIMARY KEY,
    post_slug VARCHAR REFERENCES blog_posts(slug) ON DELETE SET NULL,
    created_at TIMESTAMP WITH TIME ZONE NOT NULL DEFAULT NOW(),
    CONSTRAINT email_is_normalized CHECK (email = lower(btrim(email)))
);
