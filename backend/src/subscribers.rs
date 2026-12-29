use axum::{extract::State, http::StatusCode, Json};
use metrics::counter;
use serde::Deserialize;
use sqlx::PgPool;

const MAX_EMAIL_LENGTH: usize = 254;

#[derive(Deserialize)]
pub struct SubscribeRequest {
    email: String,
    post_slug: Option<String>,
    /// Honeypot: hidden in the form, so only bots fill it in.
    #[serde(default)]
    website: String,
}

/// Known addresses and bots get the same answer as new subscribers, so the
/// endpoint does not reveal who is on the list.
pub async fn subscribe(
    State(pool): State<PgPool>,
    Json(request): Json<SubscribeRequest>,
) -> Result<StatusCode, StatusCode> {
    if !request.website.is_empty() {
        counter!("blog_subscribe_requests_total", "result" => "bot").increment(1);
        return Ok(StatusCode::NO_CONTENT);
    }
    let email = normalize_email(&request.email).ok_or(StatusCode::UNPROCESSABLE_ENTITY)?;

    let inserted = sqlx::query(
        "INSERT INTO email_subscribers (email, post_slug) VALUES ($1, (SELECT slug FROM blog_posts WHERE slug = $2)) ON CONFLICT (email) DO NOTHING",
    )
    .bind(email)
    .bind(request.post_slug)
    .execute(&pool)
    .await
    .map_err(|error| {
        tracing::warn!(%error, "Failed to store subscriber");
        StatusCode::INTERNAL_SERVER_ERROR
    })?
    .rows_affected();

    let result = if inserted == 1 { "new" } else { "known" };
    counter!("blog_subscribe_requests_total", "result" => result).increment(1);
    Ok(StatusCode::NO_CONTENT)
}

fn normalize_email(email: &str) -> Option<String> {
    let email = email.trim().to_lowercase();
    let (local, domain) = email.rsplit_once('@')?;
    let valid = email.len() <= MAX_EMAIL_LENGTH
        && !local.is_empty()
        && !local.contains('@')
        && domain.contains('.')
        && domain.split('.').all(|label| !label.is_empty())
        && !email.chars().any(|c| c.is_whitespace() || c.is_control());
    valid.then_some(email)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_valid_addresses() {
        assert_eq!(
            normalize_email("  Jane.Doe+blog@Example.COM ").as_deref(),
            Some("jane.doe+blog@example.com")
        );
    }

    #[test]
    fn rejects_invalid_addresses() {
        let too_long = format!("{}@example.com", "a".repeat(MAX_EMAIL_LENGTH));
        for email in [
            "",
            "jane",
            "@example.com",
            "jane@",
            "jane@localhost",
            "jane@example..com",
            "jane@example.com.",
            "ja ne@example.com",
            "jane@example.com\nbcc:x@example.com",
            "jane@doe@example.com",
            &too_long,
        ] {
            assert_eq!(normalize_email(email), None, "{email:?}");
        }
    }
}
