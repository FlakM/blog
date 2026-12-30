//! Tolerant parsing of ActivityPub documents written by other servers.
//!
//! ActivityStreams lets most properties be a single value, a list, a bare id
//! or an embedded object, and servers use all of these forms.

use chrono::{DateTime, Utc};
use serde::{de::DeserializeOwned, Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use url::Url;

/// Custom emoji by shortcode, colons included
pub type Emojis = BTreeMap<String, Url>;

fn values(value: Value) -> Vec<Value> {
    match value {
        Value::Null => vec![],
        Value::Array(values) => values,
        value => vec![value],
    }
}

/// Every element that parses, whether the property was a list or a single value
pub fn many<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(values(Value::deserialize(deserializer)?)
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

/// The first element that parses, for properties that describe one thing
pub fn first<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(many(deserializer)?.into_iter().next())
}

/// A web address given as a string, a `Link` or a list of either, HTML preferred
pub fn web_url<'de, D>(deserializer: D) -> Result<Option<Url>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Target {
        Url(Url),
        Link {
            href: Url,
            #[serde(default, rename = "mediaType")]
            media_type: Option<String>,
        },
    }

    let mut fallback = None;
    for target in many::<D, Target>(deserializer)? {
        let (url, html) = match target {
            Target::Url(url) => (url, false),
            Target::Link { href, media_type } => (href, media_type.as_deref() == Some("text/html")),
        };
        if !matches!(url.scheme(), "http" | "https") {
            continue;
        }
        if html {
            return Ok(Some(url));
        }
        fallback.get_or_insert(url);
    }
    Ok(fallback)
}

/// Another object, given by id or embedded
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub enum Reference {
    Id(Url),
    Object { id: Url },
}

impl Reference {
    pub fn id(&self) -> &Url {
        match self {
            Self::Id(id) | Self::Object { id } => id,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Tag {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, deserialize_with = "first")]
    icon: Option<TagIcon>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct TagIcon {
    url: Url,
}

pub fn emojis(tags: Vec<Tag>) -> Emojis {
    tags.into_iter()
        .filter(|tag| tag.kind == "Emoji")
        .filter_map(|tag| Some((tag.name?, tag.icon?.url)))
        .filter(|(name, url)| !name.trim_matches(':').is_empty() && url.scheme() == "https")
        .map(|(name, url)| (format!(":{}:", name.trim_matches(':')), url))
        .collect()
}

/// What a reply had attached. The files stay on the author's server.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Attachment {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, rename = "mediaType", skip_serializing_if = "Option::is_none")]
    pub media_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteNote {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: Url,
    #[serde(deserialize_with = "owner")]
    pub attributed_to: Url,
    pub in_reply_to: Reference,
    #[serde(default)]
    to: Value,
    #[serde(default)]
    cc: Value,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    content_map: Option<BTreeMap<String, String>>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default, deserialize_with = "web_url")]
    url: Option<Url>,
    #[serde(default)]
    pub published: Option<DateTime<Utc>>,
    #[serde(default)]
    pub updated: Option<DateTime<Utc>>,
    #[serde(default, deserialize_with = "many")]
    tag: Vec<Tag>,
    #[serde(default, deserialize_with = "many")]
    pub attachment: Vec<Attachment>,
}

fn owner<'de, D>(deserializer: D) -> Result<Url, D::Error>
where
    D: Deserializer<'de>,
{
    first::<D, Reference>(deserializer)?
        .map(|reference| reference.id().clone())
        .ok_or_else(|| serde::de::Error::custom("missing attributedTo"))
}

impl RemoteNote {
    /// Only what everybody may read. Followers-only and direct replies are not public.
    pub fn is_public(&self) -> bool {
        [&self.to, &self.cc].into_iter().any(|audience| {
            values(audience.clone()).iter().any(|value| {
                matches!(
                    value.as_str(),
                    Some("https://www.w3.org/ns/activitystreams#Public" | "as:Public" | "Public")
                )
            })
        })
    }

    pub fn content(&self) -> &str {
        self.content
            .as_deref()
            .filter(|content| !content.is_empty())
            .or_else(|| {
                self.content_map
                    .as_ref()?
                    .values()
                    .next()
                    .map(String::as_str)
            })
            .unwrap_or_default()
    }

    /// Known only when the author's server names a single language
    pub fn language(&self) -> Option<&str> {
        let languages = self.content_map.as_ref()?;
        (languages.len() == 1)
            .then(|| languages.keys().next().map(String::as_str))
            .flatten()
    }

    /// The content warning
    pub fn summary(&self) -> Option<&str> {
        self.summary
            .as_deref()
            .map(str::trim)
            .filter(|summary| !summary.is_empty())
    }

    pub fn web_url(&self) -> &Url {
        self.url.as_ref().unwrap_or(&self.id)
    }

    pub fn emojis(&self) -> Emojis {
        emojis(self.tag.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn note(changes: Value) -> RemoteNote {
        let mut note = json!({
            "type": "Note",
            "id": "https://social.example/users/alice/statuses/1",
            "attributedTo": "https://social.example/users/alice",
            "inReplyTo": "https://fedi.flakm.com/blog/posts/example",
            "to": "https://www.w3.org/ns/activitystreams#Public",
            "content": "<p>A reply</p>"
        });
        note.as_object_mut()
            .unwrap()
            .extend(changes.as_object().unwrap().clone());
        serde_json::from_value(note).unwrap()
    }

    #[test]
    fn only_public_audiences_are_public() {
        for audience in [
            json!("https://www.w3.org/ns/activitystreams#Public"),
            json!("as:Public"),
            json!(["https://social.example/users/alice/followers", "Public"]),
        ] {
            assert!(note(json!({ "to": audience })).is_public(), "{audience}");
            assert!(
                note(json!({ "to": [], "cc": audience })).is_public(),
                "{audience}"
            );
        }
        for audience in [
            json!("https://fedi.flakm.com/blog"),
            json!(["https://social.example/users/alice/followers"]),
            json!([]),
            json!(null),
        ] {
            assert!(!note(json!({ "to": audience })).is_public(), "{audience}");
        }
    }

    #[test]
    fn mastodon_reply_keeps_warning_language_emoji_and_attachment() {
        let note = note(json!({
            "summary": "networking",
            "sensitive": true,
            "contentMap": { "pl": "<p>Odpowiedź :blobcat:</p>" },
            "url": "https://social.example/@alice/1",
            "attachment": [{
                "type": "Document",
                "mediaType": "image/png",
                "url": "https://social.example/1.png",
                "name": "A router",
                "blurhash": "UBL_:rOpGG",
                "width": 10
            }],
            "tag": [
                { "type": "Mention", "href": "https://fedi.flakm.com/blog", "name": "@blog@fedi.flakm.com" },
                { "type": "Emoji", "id": "https://social.example/emojis/1", "name": ":blobcat:",
                  "icon": { "type": "Image", "mediaType": "image/png", "url": "https://social.example/blobcat.png" } }
            ]
        }));

        assert_eq!(note.summary(), Some("networking"));
        assert_eq!(note.language(), Some("pl"));
        assert_eq!(note.web_url().as_str(), "https://social.example/@alice/1");
        assert_eq!(note.attachment[0].name.as_deref(), Some("A router"));
        assert_eq!(
            note.emojis()[":blobcat:"].as_str(),
            "https://social.example/blobcat.png"
        );
    }

    #[test]
    fn unusual_but_valid_shapes_are_accepted() {
        let note = note(json!({
            "attributedTo": [{ "type": "Person", "id": "https://social.example/users/alice" }],
            "inReplyTo": { "type": "Note", "id": "https://fedi.flakm.com/blog/posts/example" },
            "content": null,
            "contentMap": { "en": "Hi", "pl": "Cześć" },
            "summary": null,
            "url": [
                { "type": "Link", "mediaType": "application/activity+json", "href": "https://social.example/1.json" },
                { "type": "Link", "mediaType": "text/html", "href": "https://social.example/1" }
            ],
            "tag": { "type": "Mention" },
            "attachment": { "type": "Image", "url": "https://social.example/1.png" }
        }));

        assert_eq!(
            note.attributed_to.as_str(),
            "https://social.example/users/alice"
        );
        assert_eq!(
            note.in_reply_to.id().as_str(),
            "https://fedi.flakm.com/blog/posts/example"
        );
        assert_eq!(note.content(), "Hi");
        assert_eq!(note.language(), None);
        assert_eq!(note.summary(), None);
        assert_eq!(note.web_url().as_str(), "https://social.example/1");
        assert_eq!(note.attachment.len(), 1);
    }

    #[test]
    fn unsafe_links_and_emoji_are_dropped() {
        let note = note(json!({
            "url": "javascript:alert(1)",
            "tag": [
                { "type": "Emoji", "name": "::", "icon": { "url": "https://social.example/a.png" } },
                { "type": "Emoji", "name": "http", "icon": { "url": "http://social.example/a.png" } }
            ]
        }));

        assert_eq!(note.web_url(), &note.id);
        assert!(note.emojis().is_empty());
    }
}
