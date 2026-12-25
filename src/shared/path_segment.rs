//! A path param that is safe to place inside a storage key.
//!
//! axum percent-decodes a path segment before the handler sees it, so `..%2Fother%2Fsecret`
//! arrives as one param containing slashes. A repository that interpolates a plain `String`
//! into a key or file path then leaves the caller's prefix. Use this type for any path param
//! that reaches a key: it deserializes only from letters, digits, `_`, `-` and `.`, and never
//! from `.` or `..`.

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct SafePathSegment(String);

impl SafePathSegment {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SafePathSegment {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
        if value.is_empty()
            || value.len() > 256
            || value == "."
            || value == ".."
            || !value.chars().all(allowed)
        {
            return Err("must contain only letters, digits, '_', '-' and '.'");
        }
        Ok(Self(value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_one_plain_segment() {
        assert!(SafePathSegment::try_from("default-2.v1".to_string()).is_ok());
    }

    #[test]
    fn refuses_anything_that_could_leave_the_prefix() {
        for bad in ["", ".", "..", "../other", "a/b", "a\\b", "a b"] {
            assert!(
                SafePathSegment::try_from(bad.to_string()).is_err(),
                "{bad:?}"
            );
        }
    }

    /// The reason the type exists: one encoded segment reaches a handler with its slashes decoded.
    #[tokio::test]
    async fn an_encoded_slash_is_decoded_inside_one_segment() {
        use axum::{
            Router, body::Body, extract::Path, http::Request, http::StatusCode, routing::get,
        };
        use http_body_util::BodyExt;
        use tower::ServiceExt;

        let app = Router::new()
            .route(
                "/raw/{name}",
                get(|Path(name): Path<String>| async move { name }),
            )
            .route(
                "/safe/{name}",
                get(|Path(name): Path<SafePathSegment>| async move { name.0 }),
            );
        let send = |uri: &'static str| {
            app.clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        };

        let raw = send("/raw/..%2Fother%2Fsecret").await.unwrap();
        let body = raw.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"../other/secret");

        assert_eq!(
            send("/safe/..%2Fother%2Fsecret").await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            send("/safe/default").await.unwrap().status(),
            StatusCode::OK
        );
    }
}
