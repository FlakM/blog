use crate::correlation::CorrelationContext;
use axum::{
    extract::{Extension, Path, State},
    http::{HeaderMap, StatusCode},
    response::Json,
};
use chrono::Utc;
use metrics::{counter, gauge, histogram};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::collections::BTreeMap;
use tracing::{info, instrument, warn};

const MAX_PER_REQUEST: i32 = 50;
const MAX_PER_HOUR: i32 = 500;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reaction {
    #[default]
    Heart,
    Fire,
    Mindblown,
    Crab,
    Lol,
    Rocket,
    Party,
    Coffee,
}

impl Reaction {
    const ALL: [Self; 8] = [
        Self::Heart,
        Self::Fire,
        Self::Mindblown,
        Self::Crab,
        Self::Lol,
        Self::Rocket,
        Self::Party,
        Self::Coffee,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Self::Heart => "heart",
            Self::Fire => "fire",
            Self::Mindblown => "mindblown",
            Self::Crab => "crab",
            Self::Lol => "lol",
            Self::Rocket => "rocket",
            Self::Party => "party",
            Self::Coffee => "coffee",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == value)
    }
}

#[derive(Debug, Deserialize)]
pub struct LikeRequest {
    #[serde(default)]
    reaction: Reaction,
    #[serde(default = "one")]
    count: i32,
}

impl Default for LikeRequest {
    fn default() -> Self {
        Self {
            reaction: Reaction::default(),
            count: 1,
        }
    }
}

fn one() -> i32 {
    1
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct LikeResponse {
    pub success: bool,
    pub message: String,
    pub capped: bool,
    pub local_likes: i64,
    pub fediverse_likes: i64,
    pub total_likes: i64,
    pub reactions: BTreeMap<Reaction, i64>,
}

#[derive(Debug, Default)]
struct LikeCounts {
    local: BTreeMap<Reaction, i64>,
    fediverse_likes: i64,
}

impl LikeCounts {
    fn into_response(self, success: bool, capped: bool, message: &str) -> LikeResponse {
        let local_likes: i64 = self.local.values().sum();
        let mut reactions = self.local;
        if self.fediverse_likes > 0 {
            *reactions.entry(Reaction::Heart).or_default() += self.fediverse_likes;
        }
        LikeResponse {
            success,
            message: message.to_string(),
            capped,
            local_likes,
            fediverse_likes: self.fediverse_likes,
            total_likes: local_likes + self.fediverse_likes,
            reactions,
        }
    }
}

fn hash_ip(ip: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(ip.as_bytes());
    let result = hasher.finalize();
    hex::encode(result)
}

#[instrument(skip(pool, headers, correlation_ctx), fields(post_slug = %post_slug))]
pub async fn like_post(
    Path(post_slug): Path<String>,
    State(pool): State<PgPool>,
    Extension(correlation_ctx): Extension<CorrelationContext>,
    headers: HeaderMap,
    body: Option<Json<LikeRequest>>,
) -> Result<Json<LikeResponse>, StatusCode> {
    let start_time = std::time::Instant::now();
    counter!("blog_likes_requests_total", "endpoint" => "like_post").increment(1);
    let Json(LikeRequest { reaction, count }) = body.unwrap_or_default();
    let count = count.clamp(1, MAX_PER_REQUEST);

    // Extract IP address from Cloudflare headers or fallback
    let user_ip = extract_user_ip(&headers);
    let user_ip_hash = hash_ip(&user_ip);

    let user_agent = headers
        .get("user-agent")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("unknown")
        .to_string();

    let cf_country = headers
        .get("cf-ipcountry")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());

    let cf_connecting_ip = headers
        .get("cf-connecting-ip")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string());

    let cf_connecting_ip_hash = cf_connecting_ip.as_ref().map(|ip| hash_ip(ip));

    info!(
        post_slug = %post_slug,
        user_ip_hash = %user_ip_hash,
        user_agent = %user_agent,
        cf_country = ?cf_country,
        correlation_id = %correlation_ctx.correlation_id,
        request_id = %correlation_ctx.request_id,
        "Processing like request"
    );

    // Check if the post exists
    let post_exists = sqlx::query!("SELECT slug FROM blog_posts WHERE slug = $1", post_slug)
        .fetch_optional(&pool)
        .await
        .map_err(|e| {
            warn!("Database error checking post existence: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    if post_exists.is_none() {
        counter!("blog_likes_errors_total", "reason" => "post_not_found").increment(1);
        histogram!("blog_likes_request_duration_ms", "endpoint" => "like_post", "status" => "error")
            .record(start_time.elapsed().as_millis() as f64);
        return Ok(Json(LikeResponse {
            message: "Blog post not found".to_string(),
            ..Default::default()
        }));
    }

    // Create hour bucket for rate limiting (format: 'YYYY-MM-DD HH')
    let now = Utc::now();
    let hour_bucket = now.format("%Y-%m-%d %H").to_string();

    let stored: i32 = sqlx::query_scalar(
        r#"
        INSERT INTO blog_post_likes (post_slug, user_ip_hash, user_agent, cf_country, cf_connecting_ip_hash, liked_at, hour_bucket, reaction, count)
        VALUES ($1, $2, $3, $4, $5, NOW(), $6, $7, $8)
        ON CONFLICT (post_slug, user_ip_hash, hour_bucket, reaction)
        DO UPDATE SET count = LEAST(blog_post_likes.count + EXCLUDED.count, $9), liked_at = NOW()
        RETURNING count
        "#,
    )
    .bind(&post_slug)
    .bind(&user_ip_hash)
    .bind(&user_agent)
    .bind(&cf_country)
    .bind(&cf_connecting_ip_hash)
    .bind(&hour_bucket)
    .bind(reaction.as_str())
    .bind(count)
    .bind(MAX_PER_HOUR)
    .fetch_one(&pool)
    .await
    .map_err(|e| {
        warn!("Database error inserting like: {}", e);
        counter!("blog_likes_errors_total", "reason" => "database_error").increment(1);
        histogram!("blog_likes_request_duration_ms", "endpoint" => "like_post", "status" => "error")
            .record(start_time.elapsed().as_millis() as f64);
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let capped = stored >= MAX_PER_HOUR;
    if capped {
        counter!("blog_likes_rate_limited_total").increment(1);
    }
    info!(post_slug = %post_slug, user_ip_hash = %user_ip_hash, reaction = reaction.as_str(), count, capped, "Like recorded");
    counter!("blog_likes_successful_total", "reaction" => reaction.as_str())
        .increment(count as u64);

    let counts = get_like_counts(&pool, &post_slug).await.unwrap_or_default();
    let message = if capped {
        "That's the hourly limit for this reaction"
    } else {
        "Like recorded successfully"
    };
    let response = counts.into_response(true, capped, message);

    gauge!("blog_post_likes_total", "post_slug" => post_slug.clone())
        .set(response.total_likes as f64);
    histogram!("blog_likes_request_duration_ms", "endpoint" => "like_post", "status" => "success")
        .record(start_time.elapsed().as_millis() as f64);

    Ok(Json(response))
}

#[instrument(skip(pool, correlation_ctx), fields(post_slug = %post_slug))]
pub async fn get_likes(
    Path(post_slug): Path<String>,
    State(pool): State<PgPool>,
    Extension(correlation_ctx): Extension<CorrelationContext>,
) -> Result<Json<LikeResponse>, StatusCode> {
    let start_time = std::time::Instant::now();
    counter!("blog_likes_requests_total", "endpoint" => "get_likes").increment(1);

    info!(
        post_slug = %post_slug,
        correlation_id = %correlation_ctx.correlation_id,
        request_id = %correlation_ctx.request_id,
        "Retrieving like count"
    );

    let counts = get_like_counts(&pool, &post_slug).await.map_err(|e| {
        warn!(
            error = %e,
            post_slug = %post_slug,
            correlation_id = %correlation_ctx.correlation_id,
            "Database error getting like count"
        );
        counter!("blog_likes_errors_total", "reason" => "database_error").increment(1);
        histogram!("blog_likes_request_duration_ms", "endpoint" => "get_likes", "status" => "error")
            .record(start_time.elapsed().as_millis() as f64);
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    let response = counts.into_response(true, false, "Like count retrieved successfully");
    info!(
        post_slug = %post_slug,
        total_likes = %response.total_likes,
        correlation_id = %correlation_ctx.correlation_id,
        "Like count retrieved successfully"
    );

    histogram!("blog_likes_request_duration_ms", "endpoint" => "get_likes", "status" => "success")
        .record(start_time.elapsed().as_millis() as f64);

    Ok(Json(response))
}

#[instrument(skip(pool))]
async fn get_like_counts(pool: &PgPool, post_slug: &str) -> Result<LikeCounts, sqlx::Error> {
    let start_time = std::time::Instant::now();

    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT reaction, SUM(count)::BIGINT FROM blog_post_likes WHERE post_slug = $1 GROUP BY reaction",
    )
    .bind(post_slug)
    .fetch_all(pool)
    .await?;
    let fediverse_likes: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM fediverse_reactions WHERE post_slug = $1 AND kind = 'Like'",
    )
    .bind(post_slug)
    .fetch_one(pool)
    .await?;

    histogram!("blog_database_query_duration_ms", "query" => "get_like_count")
        .record(start_time.elapsed().as_millis() as f64);

    let local = rows
        .into_iter()
        .filter_map(|(reaction, n)| Some((Reaction::parse(&reaction)?, n)))
        .collect();
    Ok(LikeCounts {
        local,
        fediverse_likes,
    })
}

fn extract_user_ip(headers: &HeaderMap) -> String {
    // Try to get the real IP from Cloudflare headers first
    if let Some(cf_connecting_ip) = headers.get("cf-connecting-ip") {
        if let Ok(ip) = cf_connecting_ip.to_str() {
            return ip.to_string();
        }
    }

    // Fallback to other common headers
    let ip_headers = [
        "x-forwarded-for",
        "x-real-ip",
        "x-client-ip",
        "cf-pseudo-ipv4",
    ];

    for header_name in &ip_headers {
        if let Some(header_value) = headers.get(*header_name) {
            if let Ok(ip_str) = header_value.to_str() {
                // X-Forwarded-For can contain multiple IPs, take the first one
                let ip = ip_str.split(',').next().unwrap_or(ip_str).trim();
                if !ip.is_empty() {
                    return ip.to_string();
                }
            }
        }
    }

    // Ultimate fallback
    "unknown".to_string()
}
