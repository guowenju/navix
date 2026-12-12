use shared_rs::dto::api::{ApiResponse, AppErrorCode};
use sqlx::error::DatabaseError;
use sqlx::sqlite::SqliteError;

pub type DbResult<T> = Result<T, DbError>;

/// 客户端数据库命令的响应，将失败响应装箱后交给 Tauri 序列化。
pub type DbCommandResult<T> = Result<ApiResponse<T>, Box<ApiResponse<()>>>;

#[derive(Debug)]
pub enum DbError {
    Busy,
    ReadOnly,
    Constraint,
    Sqlx(sqlx::Error),
    Migrate(sqlx::migrate::MigrateError),
    Io(std::io::Error),
}

impl DbError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Busy => "DB.BUSY",
            Self::ReadOnly => "DB.READ_ONLY",
            Self::Constraint => "DB.CONSTRAINT",
            Self::Sqlx(_) | Self::Migrate(_) | Self::Io(_) => "DB.UNKNOWN",
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            Self::Busy => "database is busy",
            Self::ReadOnly => "database is read-only",
            Self::Constraint => "database constraint violated",
            Self::Sqlx(_) | Self::Migrate(_) => "database operation failed",
            Self::Io(_) => "database I/O failed",
        }
    }

    /// 将数据库错误转换为 Tauri 命令的失败响应。
    pub fn into_response(self) -> Box<ApiResponse<()>> {
        Box::new(ApiResponse::failure(
            AppErrorCode::InternalDbError,
            format!("{}: {}", self.code(), self.message()),
            500,
            None,
        ))
    }
}

impl From<sqlx::Error> for DbError {
    fn from(value: sqlx::Error) -> Self {
        if let sqlx::Error::Database(err) = &value
            && let Some(sqlite_err) = err.try_downcast_ref::<SqliteError>()
        {
            return match sqlite_err.code().as_deref() {
                Some("5") | Some("6") => Self::Busy,
                Some("8") => Self::ReadOnly,
                Some("1555") | Some("2067") | Some("787") => Self::Constraint,
                _ => Self::Sqlx(value),
            };
        }

        Self::Sqlx(value)
    }
}

impl From<std::io::Error> for DbError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<sqlx::migrate::MigrateError> for DbError {
    fn from(value: sqlx::migrate::MigrateError) -> Self {
        Self::Migrate(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::ipc::InvokeResponse;

    /// 验证装箱后的数据库错误仍通过 Tauri 返回原有的失败响应。
    #[test]
    fn boxed_db_error_preserves_invoke_response() {
        let result: DbCommandResult<()> = Err(DbError::Busy.into_response());
        let expected = ApiResponse::<()>::failure(
            AppErrorCode::InternalDbError,
            "DB.BUSY: database is busy",
            500,
            None,
        );

        let InvokeResponse::Err(error) = InvokeResponse::from(result) else {
            panic!("数据库错误应通过 Tauri 的失败分支返回");
        };
        assert_eq!(error.0, serde_json::to_value(expected).unwrap());
    }
}
