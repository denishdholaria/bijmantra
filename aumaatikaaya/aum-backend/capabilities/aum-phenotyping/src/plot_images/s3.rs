use std::time::{Duration, SystemTime};

use aws_credential_types::Credentials;
use aws_sigv4::{
    http_request::{PayloadChecksumKind, SignableBody, SignableRequest, SigningSettings, sign},
    sign::v4,
};
use axum::{
    body::Bytes,
    http::{Method, Request, StatusCode, header},
};
use reqwest::{Client, Url};
use uuid::Uuid;

use super::PNG;

pub(super) struct S3 {
    client: Client,
    bucket: String,
    endpoint: Url,
    region: String,
    credentials: Credentials,
}

impl S3 {
    pub(super) fn from_env(production: bool) -> Result<Option<Self>, &'static str> {
        let bucket = match std::env::var("AUM_PLOT_IMAGE_S3_BUCKET") {
            Ok(value) if !value.trim().is_empty() => value,
            Err(std::env::VarError::NotPresent) => return Ok(None),
            _ => return Err("invalid AUM_PLOT_IMAGE_S3_BUCKET"),
        };
        let required = |key| {
            std::env::var(key)
                .ok()
                .filter(|value| !value.trim().is_empty())
                .ok_or(key)
        };
        let endpoint = Url::parse(&required("AUM_PLOT_IMAGE_S3_ENDPOINT")?)
            .map_err(|_| "invalid plot image endpoint")?;
        let loopback = endpoint
            .host_str()
            .is_some_and(|host| matches!(host, "127.0.0.1" | "localhost" | "[::1]"));
        let allowed_scheme = endpoint.scheme() == "https"
            || (!production && loopback && endpoint.scheme() == "http");
        if !allowed_scheme
            || endpoint.host_str().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            return Err("invalid plot image endpoint");
        }
        let client = Client::builder()
            .https_only(!loopback || production)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(3))
            .build()
            .map_err(|_| "invalid plot image HTTP configuration")?;
        let region = required("AUM_PLOT_IMAGE_S3_REGION")?;
        let credentials = Credentials::new(
            required("AUM_PLOT_IMAGE_S3_ACCESS_KEY")?,
            required("AUM_PLOT_IMAGE_S3_SECRET_KEY")?,
            None,
            None,
            "plot-image-storage",
        );
        Ok(Some(Self {
            client,
            bucket,
            endpoint,
            region,
            credentials,
        }))
    }

    pub(super) async fn request(
        &self,
        method: Method,
        tenant: Uuid,
        image: Uuid,
        body: Bytes,
    ) -> Result<reqwest::Response, StatusCode> {
        let unavailable = StatusCode::SERVICE_UNAVAILABLE;
        let mut url = self.endpoint.clone();
        url.path_segments_mut()
            .map_err(|_| unavailable)?
            .pop_if_empty()
            .extend([
                self.bucket.as_str(),
                "plot-images",
                &tenant.to_string(),
                &format!("{image}.png"),
            ]);
        let mut builder = Request::builder().method(method.clone()).uri(url.as_str());
        if method == Method::PUT {
            builder = builder
                .header(header::IF_NONE_MATCH, "*")
                .header(header::CONTENT_TYPE, PNG);
        }
        let mut request = builder.body(body).map_err(|_| unavailable)?;
        let identity = self.credentials.clone().into();
        let mut settings = SigningSettings::default();
        settings.payload_checksum_kind = PayloadChecksumKind::XAmzSha256;
        let params = v4::SigningParams::builder()
            .identity(&identity)
            .region(&self.region)
            .name("s3")
            .time(SystemTime::now())
            .settings(settings)
            .build()
            .map_err(|_| unavailable)?
            .into();
        let headers = request
            .headers()
            .iter()
            .map(|(key, value)| value.to_str().map(|value| (key.as_str(), value)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| unavailable)?;
        let signable = SignableRequest::new(
            method.as_str(),
            url.as_str(),
            headers.into_iter(),
            SignableBody::Bytes(request.body()),
        )
        .map_err(|_| unavailable)?;
        let (instructions, _) = sign(signable, &params)
            .map_err(|_| unavailable)?
            .into_parts();
        instructions.apply_to_request_http1x(&mut request);
        self.client
            .execute(request.try_into().map_err(|_| unavailable)?)
            .await
            .map_err(|_| unavailable)
    }
}
