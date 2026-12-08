//! HTTP error type and mappings from the application/aggregate errors.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};

use app::{AggregateError, AppError};
use domain::name::NameError;

/// An HTTP error with a status and a user-facing message.
#[derive(Debug)]
pub(crate) struct ApiError {
    status: StatusCode,
    message: String,
    needs_confirmation: bool,
}

impl ApiError {
    fn new(status: StatusCode, message: String) -> Self {
        Self {
            status,
            message,
            needs_confirmation: false,
        }
    }

    pub(crate) fn unprocessable(message: String) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, message)
    }

    pub(crate) fn not_found(what: &str) -> Self {
        Self::new(StatusCode::NOT_FOUND, format!("{what} introuvable"))
    }

    /// Name the input the error is about, e.g. one line of a team import.
    pub(crate) fn about(mut self, subject: &str) -> Self {
        self.message = format!("« {subject} » : {}", self.message);
        self
    }

    /// JSON body: the message, plus `confirm: true` when re-sending the request
    /// with its confirmation flag would carry it out.
    fn body(&self) -> serde_json::Value {
        if self.needs_confirmation {
            serde_json::json!({ "error": self.message, "confirm": true })
        } else {
            serde_json::json!({ "error": self.message })
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body())).into_response()
    }
}

impl<E: std::error::Error> From<AggregateError<E>> for ApiError {
    fn from(e: AggregateError<E>) -> Self {
        match &e {
            AggregateError::UserError(_) => {
                Self::new(StatusCode::UNPROCESSABLE_ENTITY, e.to_string())
            }
            AggregateError::AggregateConflict => Self::new(
                StatusCode::CONFLICT,
                "modification simultanée : réessayer".into(),
            ),
            _ => Self::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        }
    }
}

impl From<NameError> for ApiError {
    fn from(e: NameError) -> Self {
        Self::new(StatusCode::UNPROCESSABLE_ENTITY, e.to_string())
    }
}

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        let status = match e {
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::Command(_) => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::NeedsConfirmation(_) => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let needs_confirmation = matches!(e, AppError::NeedsConfirmation(_));
        Self {
            status,
            message: e.to_string(),
            needs_confirmation,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_request_is_flagged_in_the_body() {
        let error = ApiError::from(AppError::NeedsConfirmation("sûr ?".into()));

        assert_eq!(error.status, StatusCode::CONFLICT);
        assert_eq!(
            error.body(),
            serde_json::json!({ "error": "sûr ?", "confirm": true })
        );
    }

    #[test]
    fn concurrent_write_conflict_is_not_a_confirmation_request() {
        let error = ApiError::from(AggregateError::<std::fmt::Error>::AggregateConflict);

        assert_eq!(error.status, StatusCode::CONFLICT);
        assert_eq!(
            error.body(),
            serde_json::json!({ "error": "modification simultanée : réessayer" })
        );
    }

    #[test]
    fn refused_name_is_unprocessable_and_says_which_input() {
        let error = ApiError::from(NameError::Empty).about("ligne 3");

        assert_eq!(error.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            error.body(),
            serde_json::json!({ "error": "« ligne 3 » : nom vide" })
        );
    }

    #[test]
    fn refused_command_shows_the_domain_message_alone() {
        let error = ApiError::from(AppError::Command("terrain déjà occupé".into()));

        assert_eq!(error.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            error.body(),
            serde_json::json!({ "error": "terrain déjà occupé" })
        );
    }
}
