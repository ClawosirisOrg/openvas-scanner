//! Unified error handling within the API.
use std::error::Error;

use crate::{
    api::response::{BadRequest, BodyKind},
    database::dao::DAOError,
    scans::scheduling,
    vts::orchestrator::WorkerError,
};

use axum::{extract::rejection::JsonRejection, http::StatusCode, response::IntoResponse};
use scannerlib::{models, notus::NotusError};
use thiserror::Error;
use tokio::sync::mpsc::error::SendError;

/// Unified API error type.
#[derive(Error, Debug)]
pub enum ApiError {
    #[error("database error: {0}")]
    Database(#[from] DAOError),
    #[error("notus error: {0}")]
    Notus(#[from] NotusError),
    #[error("scheduling error: {0}")]
    Scheduling(#[from] SendError<scheduling::Message>),
    #[error("duplicate credentials")]
    DuplicateCredentials(models::Service),
    #[error("feed is not synced")]
    FeedNotSynced,
    #[error("scan still running")]
    ScanRunning,
    #[error("json error: {0}")]
    Json(#[from] JsonRejection),
    #[error("invalid user input: {0}")]
    InvalidInput(String),
    #[error("failed to fetch VT: {0}")]
    VtsError(WorkerError),
}

/// Transforms an [`ApiError`] into an `HTTP` response.
impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        tracing::warn!("{self}");

        let status: StatusCode = self.into();
        status.into_response()
    }
}

/// Transforms an ApiError into a HTTP StatusCode reflecting it's meaning.
impl From<ApiError> for StatusCode {
    fn from(value: ApiError) -> Self {
        match value {
            ApiError::Database(e) => match e {
                DAOError::DBViolation(_) => StatusCode::CONFLICT,
                DAOError::NotFound => StatusCode::NOT_FOUND,
                DAOError::Corrupt | DAOError::Infrastructure(_) => {
                    StatusCode::INTERNAL_SERVER_ERROR
                }
            },
            ApiError::Notus(e) => match e {
                NotusError::UnknownProduct(_) => StatusCode::NOT_FOUND,
                _ => StatusCode::INTERNAL_SERVER_ERROR,
            },
            ApiError::Scheduling(_) => StatusCode::INTERNAL_SERVER_ERROR,
            ApiError::DuplicateCredentials(_) => StatusCode::BAD_REQUEST,
            ApiError::FeedNotSynced => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::ScanRunning => StatusCode::CONFLICT,
            ApiError::Json(_) => StatusCode::BAD_REQUEST,
            ApiError::InvalidInput(_) => StatusCode::BAD_REQUEST,
            ApiError::VtsError(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl From<ApiError> for BodyKind {
    fn from(value: ApiError) -> Self {
        match value {
            ApiError::Json(JsonRejection::JsonSyntaxError(err)) => {
                if let Some(e) = err.source()
                    && let Some(e) = e.downcast_ref::<serde_json::Error>()
                {
                    let br = BadRequest {
                        line: e.line(),
                        column: e.column(),
                        message: e.to_string(),
                    };

                    BodyKind::json_content(StatusCode::BAD_REQUEST, &br)
                } else {
                    BodyKind::no_content(StatusCode::BAD_REQUEST)
                }
            }
            _ => BodyKind::no_content(value.into()),
        }
    }
}
