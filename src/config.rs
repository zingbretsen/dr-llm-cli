use std::env;
use color_eyre::eyre::{Result, eyre};

#[derive(Debug, Clone)]
pub struct DataRobotConfig {
    pub endpoint: String,
    pub api_token: String,
}

impl DataRobotConfig {
    pub fn from_env() -> Result<Self> {
        let endpoint = env::var("DATAROBOT_ENDPOINT")
            .map_err(|_| eyre!("DATAROBOT_ENDPOINT environment variable is required"))?;
        
        let api_token = env::var("DATAROBOT_API_TOKEN")
            .map_err(|_| eyre!("DATAROBOT_API_TOKEN environment variable is required"))?;

        Ok(Self {
            endpoint,
            api_token,
        })
    }

    pub fn masked_token(&self) -> Result<String> {
        let len = self.api_token.len();
        if len < 4 {
            return Err(eyre!("API token too short"));
        }
        
        let mask = "...";
        let first_four = &self.api_token[..4];
        let last_four = &self.api_token[len - 4..];
        Ok(format!("{}{}{}", first_four, mask, last_four))
    }
}