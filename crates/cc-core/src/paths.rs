use std::path::PathBuf;

use crate::{CcError, CcResult};

pub const APP_IDENTIFIER: &str = "com.codecauldron.desktop";
pub const DATABASE_FILENAME: &str = "codecauldron.db";

pub fn app_data_dir() -> CcResult<PathBuf> {
    if let Some(value) = std::env::var_os("CODECAULDRON_DATA_DIR")
        && !value.is_empty()
    {
        return Ok(PathBuf::from(value));
    }
    let data_dir = dirs::data_dir().ok_or_else(|| {
        CcError::new(
            "DATA_DIR_UNAVAILABLE",
            "无法确定当前用户的应用数据目录",
        )
    })?;
    Ok(data_dir.join(APP_IDENTIFIER))
}

pub fn database_path() -> CcResult<PathBuf> {
    Ok(app_data_dir()?.join(DATABASE_FILENAME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_lives_inside_the_shared_data_directory() {
        let directory = app_data_dir().expect("data directory");
        assert!(database_path().expect("database path").starts_with(directory));
    }
}
